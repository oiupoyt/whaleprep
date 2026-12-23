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

use crate::attempts::{exam_url, lock, start};
use crate::auth::{User, Viewer};
use crate::bank::Kind;
use crate::error::{Checked, Error, sign_in_address};
use crate::marking::Rules;
use crate::web::Page;
use crate::{App, Ctx};

/// How the current exam is marked, used for every custom paper.
const RULES: Rules = Rules { right: 4, wrong: -1, num_wrong: -1, num_max: None };

/// A custom paper. An empty list leaves that choice open.
#[derive(Deserialize)]
#[serde(default)]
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
              WHERE q.in_syllabus=1 AND q.answer IS NOT NULL
              AND (json_array_length(?1)=0 OR u.id IN(SELECT value FROM json_each(?1)))
              AND (json_array_length(?2)=0 OR q.difficulty IN(SELECT value FROM json_each(?2)))
              AND (json_array_length(?3)=0 OR q.year IN(SELECT value FROM json_each(?3)))
              AND (?4=0 OR q.id NOT IN(SELECT qid FROM main.tries WHERE user_id=?5))"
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

    let mut tx = lock(app).await?;
    let paper = NewPaper {
        owner: user,
        bank_paper: None,
        title: &title(&picked),
        minutes: want.minutes,
        rules: &serde_json::to_string(&RULES)?,
        qids: &picked.iter().map(|q| q.id).collect::<Vec<_>>(),
    };
    let id = insert(&mut tx, app.clock.now(), &paper).await?;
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

/// Gives the student's copy of a real paper. An older copy is used again only while the bank still
/// says the same, so corrections reach the next try and past results keep what was asked.
pub async fn from_bank(app: &App, user: &str, bank_paper: i64) -> Result<String, Error> {
    let mut tx = lock(app).await?;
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
#[derive(sqlx::FromRow)]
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

/// Published papers, newest first.
pub async fn real_papers(app: &App) -> Result<Vec<RealPaper>, Error> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.title, p.date, p.shift, p.year, p.minutes, p.expected, count(q.id) AS held, count(q.id)-count(q.answer) AS unmarked
         FROM bank.papers p JOIN bank.questions q ON q.paper_id=p.id
         WHERE p.published=1 GROUP BY p.id ORDER BY p.date DESC, p.shift DESC",
    )
    .fetch_all(&app.db)
    .await?)
}

/// A unit the builder can offer, with how many questions it has.
#[derive(sqlx::FromRow)]
pub struct UnitChoice {
    pub id: i64,
    pub name: String,
    pub subject: String,
    pub questions: i64,
}

/// Units with something to ask. Units on topics NTA has removed have nothing, so they are left out.
pub async fn unit_choices(app: &App) -> Result<Vec<UnitChoice>, Error> {
    Ok(sqlx::query_as(
        "SELECT u.id, u.name, u.subject, count(*) AS questions
         FROM bank.units u JOIN bank.topics t ON t.unit_id=u.id JOIN bank.questions q ON q.topic_id=t.id
         WHERE q.in_syllabus=1 AND q.answer IS NOT NULL
         GROUP BY u.id ORDER BY CASE u.subject WHEN 'Physics' THEN 0 WHEN 'Chemistry' THEN 1 ELSE 2 END, u.ord",
    )
    .fetch_all(&app.db)
    .await?)
}

/// Years the builder can offer, newest first.
pub async fn year_choices(app: &App) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar("SELECT DISTINCT year FROM bank.questions WHERE in_syllabus=1 AND answer IS NOT NULL ORDER BY year DESC").fetch_all(&app.db).await?)
}

pub fn routes() -> Router<Ctx> {
    Router::new()
        .route("/papers", get(papers_page))
        .route("/papers/real/{id}", post(take_real))
        .route("/api/papers/count", post(count))
        .route("/api/papers", post(create))
        .route("/s/{share}", get(shared_page))
}

#[derive(Template)]
#[template(path = "papers.html")]
struct PapersPage<'a> {
    page: Page<'a>,
    real: Vec<RealPaper>,
    units: Vec<UnitChoice>,
    years: Vec<i64>,
}

async fn papers_page(State(ctx): State<Ctx>, user: User) -> Result<Html<String>, Error> {
    let page = PapersPage {
        page: user.page(&ctx, "papers"),
        real: real_papers(&ctx).await?,
        units: unit_choices(&ctx).await?,
        years: year_choices(&ctx).await?,
    };
    Ok(Html(page.render()?))
}

async fn take_real(State(ctx): State<Ctx>, user: User, Path(id): Path<String>) -> Result<Redirect, Error> {
    let paper = from_bank(&ctx, &user.id, id.parse().map_err(|_| Error::NotFound)?).await?;
    Ok(Redirect::to(&exam_url(&start(&ctx, &user.id, &paper).await?)))
}

async fn count(State(ctx): State<Ctx>, user: User, Checked(Json(want)): Checked<Json<Want>>) -> Result<Json<serde_json::Value>, Error> {
    Ok(Json(serde_json::json!({ "available": available(&ctx, &user.id, &want).await? })))
}

async fn create(State(ctx): State<Ctx>, user: User, Checked(Json(want)): Checked<Json<Want>>) -> Result<Json<serde_json::Value>, Error> {
    let paper = build(&ctx, &user.id, &want).await?;
    Ok(Json(serde_json::json!({ "start_url": format!("/papers/{paper}/start") })))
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
