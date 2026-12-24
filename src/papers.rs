use std::collections::BTreeMap;

use askama::Template;
use axum::extract::{Path, State};
use axum::http::{Method, Uri};
use axum::response::{Html, Redirect};
use axum::routing::{get, post};
use axum::{Json, Router};
use rand::seq::SliceRandom;
use serde::Deserialize;
use sqlx::sqlite::SqliteConnection;

use crate::attempts::{GRACE, close_overdue_of, exam_url, start};
use crate::auth::{User, Viewer};
use crate::bank::{Kind, Track, Unit, published, units};
use crate::error::{Checked, Error, sign_in_address};
use crate::marking::CURRENT;
use crate::time::{date_words, ist_date};
use crate::web::{NeetPapers, Page, Subject, by_subject};
use crate::{App, Ctx};

/// How many papers nobody has started are kept for each student.
const UNSTARTED: i64 = 50;

/// A custom paper. An empty list leaves that choice open.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Want {
    pub units: Vec<i64>,
    pub count: usize,
    pub minutes: i64,
    pub difficulty: Vec<String>,
    pub years: Vec<i64>,
    pub unseen_only: bool,
}

impl Default for Want {
    fn default() -> Self {
        Self { units: vec![], count: 30, minutes: 60, difficulty: vec![], years: vec![], unseen_only: false }
    }
}

/// The questions custom papers may use, narrowed by a `Want` bound with `bind_want!`.
macro_rules! matching {
    ($select:literal) => {
        concat!(
            $select,
            " FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id
              WHERE u.exam='main' AND q.in_syllabus=1 AND q.answer IS NOT NULL
              AND (json_array_length(?1)=0 OR u.id IN(SELECT value FROM json_each(?1)))
              AND (json_array_length(?2)=0 OR q.difficulty IN(SELECT value FROM json_each(?2)))
              AND (json_array_length(?3)=0 OR q.year IN(SELECT value FROM json_each(?3)))
              AND (?4=0 OR q.id NOT IN(
                SELECT t.qid FROM main.tries t JOIN bank.units u2 ON u2.id=t.unit_id
                WHERE t.user_id=?5 AND u2.exam IN('main','advanced')
              ))"
        )
    };
}

macro_rules! bind_want {
    ($query:expr, $want:expr, $user:expr) => {
        $query
            .bind(sqlx::types::Json(&$want.units))
            .bind(sqlx::types::Json(&$want.difficulty))
            .bind(sqlx::types::Json(&$want.years))
            .bind($want.unseen_only)
            .bind($user)
    };
}

pub async fn available(app: &App, user: &str, want: &Want) -> Result<i64, Error> {
    Ok(bind_want!(sqlx::query_scalar(matching!("SELECT count(*)")), want, user).fetch_one(&app.db).await?)
}

#[derive(sqlx::FromRow)]
struct Candidate {
    id: i64,
    kind: Kind,
    unit_id: i64,
    unit: String,
    subject: String,
}

/// Builds a new random paper and gives its id.
pub async fn build(app: &App, user: &str, want: &Want) -> Result<String, Error> {
    if !(5..=90).contains(&want.count) {
        return Err(Error::BadInput("Choose between 5 and 90 questions.".into()));
    }
    if !(5..=180).contains(&want.minutes) {
        return Err(Error::BadInput("Choose between 5 and 180 minutes.".into()));
    }
    let query = sqlx::query_as(matching!("SELECT q.id, q.kind, u.id AS unit_id, u.name AS unit, u.subject"));
    let found: Vec<Candidate> = bind_want!(query, want, user).fetch_all(&app.db).await?;
    if found.len() < want.count {
        let (n, match_) = (found.len(), if found.len() == 1 { "question matches" } else { "questions match" });
        return Err(Error::BadInput(format!("Only {n} {match_}. Ask for fewer or change your choices.")));
    }
    let picked = pick(found, want.count);

    let mut tx = app.write().await?;
    let paper = NewPaper {
        owner: user,
        bank_paper: None,
        title: &title(&picked),
        minutes: want.minutes,
        rules: &serde_json::to_string(&CURRENT)?,
        qids: &picked.iter().map(|q| q.id).collect::<Vec<_>>(),
    };
    let id = insert(&mut tx, app.clock.now(), &paper).await?;
    sqlx::query(
        "DELETE FROM papers WHERE id IN(
           SELECT p.id FROM papers p WHERE p.owner_id=? AND p.bank_paper_id IS NULL
           AND NOT EXISTS(SELECT 1 FROM attempts a WHERE a.paper_id=p.id)
           ORDER BY p.created_at DESC, p.rowid DESC LIMIT -1 OFFSET ?)",
    )
    .bind(user)
    .bind(UNSTARTED)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// Picks at random, spread evenly over the subjects and then over each subject's units. The result is
/// in the real exam's order: by subject, with the numericals last in each.
fn pick(found: Vec<Candidate>, count: usize) -> Vec<Candidate> {
    let mut subjects: BTreeMap<usize, BTreeMap<i64, Vec<Candidate>>> = BTreeMap::new();
    for question in found {
        subjects.entry(subject_place(&question.subject)).or_default().entry(question.unit_id).or_default().push(question);
    }
    let sizes: Vec<usize> = subjects.values().map(|units| units.values().map(Vec::len).sum()).collect();
    let mut picked = Vec::with_capacity(count);
    for (units, share) in subjects.into_values().zip(share_out(count, &sizes)) {
        let sizes: Vec<usize> = units.values().map(Vec::len).collect();
        let mut from_subject = Vec::with_capacity(share);
        for (mut questions, share) in units.into_values().zip(share_out(share, &sizes)) {
            questions.shuffle(&mut rand::thread_rng());
            from_subject.extend(questions.into_iter().take(share));
        }
        from_subject.shuffle(&mut rand::thread_rng());
        from_subject.sort_by_key(|question| question.kind == Kind::Num);
        picked.extend(from_subject);
    }
    picked
}

fn subject_place(subject: &str) -> usize {
    ["Physics", "Chemistry", "Maths"].iter().position(|name| *name == subject).unwrap_or(usize::MAX)
}

/// Splits `total` over groups that hold `sizes` things, as evenly as the sizes allow.
fn share_out(total: usize, sizes: &[usize]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.shuffle(&mut rand::thread_rng());
    let mut shares = vec![0; sizes.len()];
    let mut left = total.min(sizes.iter().sum());
    while left > 0 {
        for &i in &order {
            if left > 0 && shares[i] < sizes[i] {
                shares[i] += 1;
                left -= 1;
            }
        }
    }
    shares
}

/// Names the unit if there is only one, otherwise the subjects.
fn title(picked: &[Candidate]) -> String {
    let mut subjects: Vec<&str> = picked.iter().map(|q| q.subject.as_str()).collect();
    subjects.dedup();
    let about = match (picked, &subjects[..]) {
        ([first, rest @ ..], _) if rest.iter().all(|q| q.unit_id == first.unit_id) => first.unit.clone(),
        (_, [before @ .., last]) if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        _ => subjects.concat(),
    };
    format!("{about}, {} questions", picked.len())
}

struct NewPaper<'a> {
    owner: &'a str,
    bank_paper: Option<i64>,
    title: &'a str,
    minutes: i64,
    rules: &'a str,
    qids: &'a [i64],
}

async fn insert(tx: &mut SqliteConnection, now: i64, paper: &NewPaper<'_>) -> Result<String, Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let share = uuid::Uuid::new_v4().simple().to_string();
    sqlx::query("INSERT INTO papers(id,owner_id,bank_paper_id,title,minutes,rules,share,created_at) VALUES(?,?,?,?,?,?,?,?)")
        .bind(&id)
        .bind(paper.owner)
        .bind(paper.bank_paper)
        .bind(paper.title)
        .bind(paper.minutes)
        .bind(paper.rules)
        .bind(share)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO paper_questions(paper_id,qid,ord) SELECT ?, value, key FROM json_each(?)")
        .bind(&id)
        .bind(sqlx::types::Json(paper.qids))
        .execute(tx)
        .await?;
    Ok(id)
}

/// Gives the copy of a real paper the student should sit: the one they are in the middle of, whatever
/// the bank says now, or their last copy while the bank still says the same, or a new one. So
/// corrections reach the next try, and past results keep what was asked.
pub async fn from_bank(app: &App, user: &str, bank_paper: i64) -> Result<String, Error> {
    let mut tx = app.write().await?;
    let open: Option<String> = sqlx::query_scalar(
        "SELECT p.id FROM attempts a JOIN papers p ON p.id=a.paper_id
         WHERE a.user_id=? AND p.bank_paper_id=? AND a.submitted_at IS NULL AND a.deadline_at>=? ORDER BY a.started_at DESC LIMIT 1",
    )
    .bind(user)
    .bind(bank_paper)
    .bind(app.clock.now() - GRACE)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(paper) = open {
        return Ok(paper);
    }
    let (title, minutes, rules): (String, i64, String) = sqlx::query_as("SELECT title, minutes, rules FROM bank.papers WHERE id=? AND published=1")
        .bind(bank_paper)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    let qids: Vec<i64> = sqlx::query_scalar("SELECT id FROM bank.questions WHERE paper_id=? ORDER BY paper_ord").bind(bank_paper).fetch_all(&mut *tx).await?;

    let copy: Option<(String, i64, String)> =
        sqlx::query_as("SELECT id, minutes, rules FROM papers WHERE owner_id=? AND bank_paper_id=? ORDER BY created_at DESC, rowid DESC LIMIT 1")
            .bind(user)
            .bind(bank_paper)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((id, copied_minutes, copied_rules)) = copy {
        let copied: Vec<i64> = sqlx::query_scalar("SELECT qid FROM paper_questions WHERE paper_id=? ORDER BY ord").bind(&id).fetch_all(&mut *tx).await?;
        if (copied, copied_minutes, &copied_rules) == (qids.clone(), minutes, &rules) {
            return Ok(id);
        }
    }
    let paper = NewPaper { owner: user, bank_paper: Some(bank_paper), title: &title, minutes, rules: &rules, qids: &qids };
    let id = insert(&mut tx, app.clock.now(), &paper).await?;
    tx.commit().await?;
    Ok(id)
}

/// A real paper students can take.
#[derive(Clone, sqlx::FromRow)]
pub struct RealPaper {
    pub id: i64,
    pub title: String,
    pub date: String,
    pub shift: i64,
    pub year: i64,
    pub minutes: i64,
    /// How many questions the exam had, and how many of them the bank holds.
    pub expected: i64,
    pub held: i64,
    /// Held questions without a verified answer.
    pub unmarked: i64,
}

impl RealPaper {
    /// Such as "7 April 2025, evening shift".
    pub fn when(&self) -> String {
        self.named(date_words)
    }

    /// The same without the year, for lists that are grouped by year.
    pub fn day(&self) -> String {
        self.named(|date| date.format("%-d %B").to_string())
    }

    fn named(&self, words: impl Fn(chrono::NaiveDate) -> String) -> String {
        sitting(&self.date, self.shift, words).unwrap_or_else(|| self.title.clone())
    }
}

/// The day and shift of a paper in words, such as "7 April 2025, evening shift".
pub(crate) fn when(date: &str, shift: i64) -> Option<String> {
    sitting(date, shift, date_words)
}

fn sitting(date: &str, shift: i64, words: impl Fn(chrono::NaiveDate) -> String) -> Option<String> {
    let shift = if shift == 1 { "morning" } else { "evening" };
    let date = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some(format!("{}, {shift} shift", words(date)))
}

/// Published papers, newest first.
pub async fn real_papers(app: &App) -> Result<Vec<RealPaper>, Error> {
    published(app).await
}

/// Years the builder can offer, newest first.
pub async fn year_choices(app: &App) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT q.year FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id
         WHERE u.exam='main' AND q.in_syllabus=1 AND q.answer IS NOT NULL ORDER BY q.year DESC",
    )
    .fetch_all(&app.db)
    .await?)
}

pub fn routes() -> Router<Ctx> {
    Router::new()
        .route("/papers", get(papers_page))
        .route("/papers/new", get(builder_page))
        .route("/papers/real/{id}", post(take_real))
        .route("/api/papers/count", post(count))
        .route("/api/papers", post(create))
        .route("/s/{share}", get(shared_page))
}

#[derive(Template)]
#[template(path = "papers.html")]
struct PapersPage<'a> {
    page: Page<'a>,
    open: Vec<OpenPaper>,
    groups: Vec<Year>,
    past: Vec<PastPaper>,
}

#[derive(sqlx::FromRow)]
struct OpenPaper {
    attempt: String,
    title: String,
}

struct Year {
    year: i64,
    papers: Vec<RealPaper>,
}

struct PastPaper {
    attempt: String,
    title: String,
    score: i64,
    max_score: i64,
    taken_on: String,
}

async fn papers_page(State(ctx): State<Ctx>, user: User) -> Result<Html<String>, Error> {
    if user.track == Track::Neet {
        return Ok(Html(NeetPapers { page: user.page(&ctx, "papers") }.render()?));
    }
    if close_overdue_of(&ctx, Some(&user.id)).await.is_err() {
        tracing::error!("an overdue paper of {} is left off the papers page", user.id);
    }
    let open = sqlx::query_as(
        "SELECT a.id AS attempt, p.title FROM attempts a JOIN papers p ON p.id=a.paper_id
         WHERE a.user_id=? AND a.submitted_at IS NULL AND a.deadline_at>=? ORDER BY a.started_at DESC",
    )
    .bind(&user.id)
    .bind(ctx.clock.now() - GRACE)
    .fetch_all(&ctx.db)
    .await?;
    let past: Vec<(String, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT a.id, p.title, a.score, a.max_score, a.submitted_at FROM attempts a JOIN papers p ON p.id=a.paper_id
         WHERE a.user_id=? AND a.submitted_at IS NOT NULL ORDER BY a.submitted_at DESC, a.rowid DESC",
    )
    .bind(&user.id)
    .fetch_all(&ctx.db)
    .await?;

    let mut groups: Vec<Year> = Vec::new();
    for paper in real_papers(&ctx).await? {
        match groups.last_mut() {
            Some(group) if group.year == paper.year => group.papers.push(paper),
            _ => groups.push(Year { year: paper.year, papers: vec![paper] }),
        }
    }
    let past = past.into_iter().map(|(attempt, title, score, max_score, at)| PastPaper { attempt, title, score, max_score, taken_on: ist_date(at) }).collect();
    Ok(Html(PapersPage { page: user.page(&ctx, "papers"), open, groups, past }.render()?))
}

#[derive(Template)]
#[template(path = "builder.html")]
struct BuilderPage<'a> {
    page: Page<'a>,
    subjects: Vec<Subject<Unit>>,
    years: Vec<i64>,
}

async fn builder_page(State(ctx): State<Ctx>, user: User) -> Result<Html<String>, Error> {
    if user.track == Track::Neet {
        return Ok(Html(NeetPapers { page: user.page(&ctx, "papers") }.render()?));
    }
    let subjects = by_subject(units(&ctx).await?.into_iter().map(|unit| (unit.subject.clone(), unit)));
    Ok(Html(BuilderPage { page: user.page(&ctx, "papers"), subjects, years: year_choices(&ctx).await? }.render()?))
}

async fn take_real(State(ctx): State<Ctx>, user: User, Path(id): Path<String>) -> Result<Redirect, Error> {
    if user.track == Track::Neet {
        return Err(Error::NotFound);
    }
    let paper = from_bank(&ctx, &user.id, id.parse().map_err(|_| Error::NotFound)?).await?;
    Ok(Redirect::to(&exam_url(&start(&ctx, &user.id, &paper).await?)))
}

async fn count(State(ctx): State<Ctx>, user: User, Checked(Json(want)): Checked<Json<Want>>) -> Result<Json<serde_json::Value>, Error> {
    if user.track == Track::Neet {
        return Err(Error::NotFound);
    }
    Ok(Json(serde_json::json!({ "available": available(&ctx, &user.id, &want).await? })))
}

async fn create(State(ctx): State<Ctx>, user: User, Checked(Json(want)): Checked<Json<Want>>) -> Result<Json<serde_json::Value>, Error> {
    if user.track == Track::Neet {
        return Err(Error::NotFound);
    }
    let paper = build(&ctx, &user.id, &want).await?;
    let share: String = sqlx::query_scalar("SELECT share FROM papers WHERE id=?").bind(&paper).fetch_one(&ctx.db).await?;
    Ok(Json(serde_json::json!({ "start_url": format!("/papers/{paper}/start"), "share_url": share_url(&share) })))
}

pub(crate) fn share_url(share: &str) -> String {
    format!("/s/{share}")
}

/// What a shared link shows before the paper starts: never a question, an answer or who made it.
#[derive(sqlx::FromRow)]
struct SharedPaper {
    id: String,
    title: String,
    minutes: i64,
    questions: i64,
    unmarked: i64,
}

#[derive(Template)]
#[template(path = "shared.html")]
struct SharedPage<'a> {
    page: Page<'a>,
    paper: SharedPaper,
    sign_in: String,
}

async fn shared_page(State(ctx): State<Ctx>, viewer: Viewer, uri: Uri, Path(share): Path<String>) -> Result<Html<String>, Error> {
    let paper: SharedPaper = sqlx::query_as(
        "SELECT p.id, p.title, p.minutes, count(*) AS questions, count(*)-count(q.answer) AS unmarked
         FROM papers p JOIN paper_questions pq ON pq.paper_id=p.id LEFT JOIN bank.questions q ON q.id=pq.qid
         WHERE p.share=? GROUP BY p.id",
    )
    .bind(share)
    .fetch_optional(&ctx.db)
    .await?
    .ok_or(Error::NotFound)?;
    let page = SharedPage { page: viewer.page(&ctx, "papers"), paper, sign_in: sign_in_address(&Method::GET, &uri) };
    Ok(Html(page.render()?))
}

#[cfg(test)]
mod tests {
    use super::share_out;

    fn sorted(total: usize, sizes: &[usize]) -> Vec<usize> {
        let mut shares = share_out(total, sizes);
        assert!(shares.iter().zip(sizes).all(|(share, size)| share <= size));
        shares.sort();
        shares
    }

    #[test]
    fn shares_are_even_until_a_group_runs_out() {
        assert_eq!(share_out(30, &[50, 50, 50]), [10, 10, 10]);
        assert_eq!(share_out(30, &[4, 50, 50]), [4, 13, 13]);
        assert_eq!(share_out(12, &[4, 4, 4]), [4, 4, 4]);
        assert_eq!(share_out(0, &[4, 4]), [0, 0]);
        assert_eq!(sorted(31, &[50, 50, 50]), [10, 10, 11]);
        assert_eq!(sorted(2, &[9; 5]), [0, 0, 0, 1, 1]);
        assert!(share_out(0, &[]).is_empty());
    }

    #[test]
    fn what_is_left_over_does_not_always_go_to_the_first_group() {
        let firsts: usize = (0..200).map(|_| share_out(1, &[9, 9])[0]).sum();
        assert!((1..200).contains(&firsts), "{firsts}");
    }
}
