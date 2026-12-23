use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use askama::Template;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::sqlite::{SqliteConnection, SqliteExecutor};

use crate::auth::User;
use crate::bank::{Kind, Question, has_maths, is_possible, paper_questions, rich};
use crate::error::{CLOSED, Checked, Error};
use crate::figures::Figures;
use crate::marking::{Given, Outcome, Rules, mark};
use crate::progress::record;
use crate::time::ist_day;
use crate::web::Page;
use crate::{App, Ctx};

/// Shown in place of a question a newer bank has dropped.
pub(crate) const GONE: &str = "<p>This question is no longer available.</p>";
/// Answers may arrive this long after the deadline, for slow networks.
pub(crate) const GRACE: i64 = 30_000;
const PAPERS_A_DAY: i64 = 30;

#[derive(Deserialize)]
pub struct Item {
    pub qid: i64,
    pub seq: i64,
    pub value: String,
    pub marked: bool,
    pub ms: i64,
}

#[derive(sqlx::FromRow)]
pub(crate) struct Attempt {
    pub id: String,
    user_id: String,
    pub paper_id: String,
    pub title: String,
    #[sqlx(json)]
    pub rules: Rules,
    started_at: i64,
    deadline_at: i64,
    pub submitted_at: Option<i64>,
}

impl Attempt {
    async fn find<'e>(db: impl SqliteExecutor<'e>, id: &str) -> Result<Self, Error> {
        sqlx::query_as(
            "SELECT a.id, a.user_id, a.paper_id, p.title, p.rules, a.started_at, a.deadline_at, a.submitted_at
             FROM attempts a JOIN papers p ON p.id=a.paper_id WHERE a.id=?",
        )
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)
    }

    /// Someone else's attempt looks the same as one that does not exist.
    async fn of<'e>(db: impl SqliteExecutor<'e>, user: &str, id: &str) -> Result<Self, Error> {
        let attempt = Self::find(db, id).await?;
        if attempt.user_id == user { Ok(attempt) } else { Err(Error::NotFound) }
    }

    fn takes_answers(&self, now: i64) -> bool {
        self.submitted_at.is_none() && now <= self.deadline_at + GRACE
    }
}

/// Gives the student's open attempt at a paper, or starts one.
pub async fn start(app: &App, user: &str, paper: &str) -> Result<String, Error> {
    let now = app.clock.now();
    let mut tx = app.write().await?;
    let minutes: i64 = sqlx::query_scalar("SELECT minutes FROM papers WHERE id=?").bind(paper).fetch_optional(&mut *tx).await?.ok_or(Error::NotFound)?;
    let open: Option<String> = sqlx::query_scalar("SELECT id FROM attempts WHERE paper_id=? AND user_id=? AND submitted_at IS NULL")
        .bind(paper)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
    if let Some(id) = open {
        let attempt = Attempt::find(&mut *tx, &id).await?;
        if attempt.takes_answers(now) {
            return Ok(id);
        }
        close(&mut tx, &attempt, now).await?;
    }
    let today: i64 = sqlx::query_scalar("SELECT count(*) FROM attempts WHERE user_id=? AND started_at>?").bind(user).bind(now - 24 * 3_600_000).fetch_one(&mut *tx).await?;
    if today >= PAPERS_A_DAY {
        return Err(Error::TooMany("You have started a lot of papers today. Try again tomorrow.".into()));
    }

    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO attempts(id,paper_id,user_id,started_at,deadline_at) VALUES(?,?,?,?,?)")
        .bind(&id)
        .bind(paper)
        .bind(user)
        .bind(now)
        .bind(now + minutes * 60_000)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO answers(attempt_id,qid) SELECT ?, qid FROM paper_questions WHERE paper_id=?")
        .bind(&id)
        .bind(paper)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// Stores answers that are newer than what is there. Gives the qid and seq now stored for each item.
pub async fn save(app: &App, user: &str, attempt: &str, items: &[Item]) -> Result<Vec<(i64, i64)>, Error> {
    let now = app.clock.now();
    // The exam page asks once a minute with nothing to store, which needs no write lock.
    if items.is_empty() && Attempt::of(&app.db, user, attempt).await?.takes_answers(now) {
        return Ok(Vec::new());
    }
    let mut tx = app.write().await?;
    let attempt = Attempt::of(&mut *tx, user, attempt).await?;
    if attempt.takes_answers(now) {
        let saved = store(&mut tx, &attempt, items).await?;
        tx.commit().await?;
        return Ok(saved);
    }
    if attempt.submitted_at.is_none() {
        close(&mut tx, &attempt, now).await?;
        tx.commit().await?;
    }
    Err(Error::Closed)
}

/// Stores the last answers and closes the attempt. Repeating it is safe, but gives `Closed` when it
/// brings an answer that came too late, so the student can be told.
pub async fn submit(app: &App, user: &str, attempt: &str, items: &[Item]) -> Result<(), Error> {
    let now = app.clock.now();
    let mut tx = app.write().await?;
    let attempt = Attempt::of(&mut *tx, user, attempt).await?;
    if attempt.takes_answers(now) {
        store(&mut tx, &attempt, items).await?;
        close(&mut tx, &attempt, now).await?;
        tx.commit().await?;
        return Ok(());
    }
    if attempt.submitted_at.is_none() {
        close(&mut tx, &attempt, now).await?;
    }
    let stored: Vec<(i64, i64)> = sqlx::query_as("SELECT qid, seq FROM answers WHERE attempt_id=?").bind(&attempt.id).fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let stored: HashMap<_, _> = stored.into_iter().collect();
    let all_there = items.iter().all(|item| stored.get(&item.qid).is_some_and(|seq| item.seq <= *seq));
    if all_there { Ok(()) } else { Err(Error::Closed) }
}

/// Closes every attempt whose time is up. One that cannot be closed does not hold up the rest.
pub async fn close_overdue(app: &App) -> Result<u64, Error> {
    close_overdue_of(app, None).await
}

/// The same for one student, or for everyone.
pub(crate) async fn close_overdue_of(app: &App, user: Option<&str>) -> Result<u64, Error> {
    let now = app.clock.now();
    let overdue: Vec<String> = sqlx::query_scalar("SELECT id FROM attempts WHERE submitted_at IS NULL AND deadline_at<?1 AND (?2 IS NULL OR user_id=?2)")
        .bind(now - GRACE)
        .bind(user)
        .fetch_all(&app.db)
        .await?;
    let (mut closed, mut failure) = (0, None);
    for id in overdue {
        match close_if_overdue(app, &id, now).await {
            Ok(did) => closed += u64::from(did),
            Err(e) => {
                tracing::error!("cannot close attempt {id}: {e:?}");
                failure = Some(e);
            }
        }
    }
    failure.map_or(Ok(closed), Err)
}

async fn close_if_overdue(app: &App, id: &str, now: i64) -> Result<bool, Error> {
    let mut tx = app.write().await?;
    let attempt = Attempt::find(&mut *tx, id).await?;
    if attempt.submitted_at.is_some() || attempt.takes_answers(now) {
        return Ok(false);
    }
    close(&mut tx, &attempt, now).await?;
    tx.commit().await?;
    Ok(true)
}

/// Gives the student's attempt once it is closed, closing it if its time is up. `None` while it is open.
pub(crate) async fn finished(app: &App, user: &str, id: &str) -> Result<Option<Attempt>, Error> {
    let now = app.clock.now();
    let attempt = Attempt::of(&app.db, user, id).await?;
    if attempt.takes_answers(now) {
        return Ok(None);
    }
    if attempt.submitted_at.is_none() {
        close_if_overdue(app, id, now).await?;
    }
    Ok(Some(Attempt::of(&app.db, user, id).await?))
}

/// Runs for as long as the server does.
pub async fn keep_closing(ctx: Ctx) {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        if let Err(e) = close_overdue(&ctx).await {
            tracing::error!("cannot close every overdue attempt: {e:?}");
        }
    }
}

#[derive(sqlx::FromRow)]
struct Slot {
    qid: i64,
    seq: i64,
    value: String,
    marked: bool,
    ms: i64,
    /// `None` when a newer bank has dropped the question.
    kind: Option<Kind>,
    subject: Option<String>,
    scored: bool,
}

async fn store(tx: &mut SqliteConnection, attempt: &Attempt, items: &[Item]) -> Result<Vec<(i64, i64)>, Error> {
    let slots: Vec<Slot> = sqlx::query_as(
        "SELECT a.qid, a.seq, a.value, a.marked, a.ms, q.kind, u.subject, q.answer IS NOT NULL AS scored FROM answers a
         LEFT JOIN bank.questions q ON q.id=a.qid LEFT JOIN bank.topics t ON t.id=q.topic_id LEFT JOIN bank.units u ON u.id=t.unit_id
         WHERE a.attempt_id=?",
    )
    .bind(&attempt.id)
    .fetch_all(&mut *tx)
    .await?;
    let mut slots: HashMap<i64, Slot> = slots.into_iter().map(|slot| (slot.qid, slot)).collect();

    let (mut saved, mut changed) = (Vec::with_capacity(items.len()), BTreeSet::new());
    for item in items {
        let slot = slots.get_mut(&item.qid).ok_or_else(|| Error::BadInput("That question is not in this paper.".into()))?;
        let possible = match slot.kind {
            Some(kind) => is_possible(kind, &item.value),
            None => is_possible(Kind::Mcq, &item.value) || is_possible(Kind::Num, &item.value),
        };
        if !possible {
            return Err(Error::BadInput(match slot.kind {
                Some(Kind::Num) => "Enter a number of at most 20 characters, such as 12 or -3.5.".into(),
                _ => "Pick one of the four answers.".into(),
            }));
        }
        if item.seq > slot.seq {
            slot.seq = item.seq;
            slot.value.clone_from(&item.value);
            slot.marked = item.marked;
            slot.ms = slot.ms.max(item.ms.clamp(0, attempt.deadline_at - attempt.started_at));
            changed.insert(item.qid);
        }
        saved.push((item.qid, slot.seq));
    }

    // Checked after every change, so one save can clear a numerical and answer another.
    if let Some(limit) = attempt.rules.num_max {
        let mut answered: HashMap<&str, usize> = HashMap::new();
        for slot in slots.values().filter(|slot| slot.kind == Some(Kind::Num) && slot.scored && !slot.value.is_empty()) {
            let count = answered.entry(slot.subject.as_deref().unwrap_or_default()).or_default();
            *count += 1;
            if *count > limit {
                return Err(Error::BadInput(format!("You have answered {limit}. Clear one first.")));
            }
        }
    }

    // Everyone else waits while this holds the lock, so all go in one statement. The rows exist; an upsert
    // finds each by its key, where UPDATE ... FROM would compare every row with every change.
    let changes = changed.iter().filter_map(|qid| slots.get(qid)).map(|slot| (slot.qid, &slot.value, slot.marked, slot.ms, slot.seq));
    sqlx::query(
        "INSERT INTO answers(attempt_id,qid,value,marked,ms,seq)
         SELECT ?2, value->>0, value->>1, value->>2, value->>3, value->>4 FROM json_each(?1) WHERE true
         ON CONFLICT DO UPDATE SET value=excluded.value, marked=excluded.marked, ms=excluded.ms, seq=excluded.seq",
    )
    .bind(sqlx::types::Json(changes.collect::<Vec<_>>()))
    .bind(&attempt.id)
    .execute(tx)
    .await?;
    Ok(saved)
}

/// Marks an open attempt and records what follows from it. The caller holds the write lock and has
/// seen that the attempt is open.
async fn close(tx: &mut SqliteConnection, attempt: &Attempt, now: i64) -> Result<(), Error> {
    // An attempt found late still ended at its deadline.
    let at = now.min(attempt.deadline_at);
    let rows: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT a.qid, a.value, a.ms FROM answers a JOIN paper_questions p ON p.paper_id=? AND p.qid=a.qid
         WHERE a.attempt_id=? ORDER BY p.ord",
    )
    .bind(&attempt.paper_id)
    .bind(&attempt.id)
    .fetch_all(&mut *tx)
    .await?;
    let ids: Vec<i64> = rows.iter().map(|(qid, ..)| *qid).collect();
    let questions = paper_questions(&mut *tx, &ids).await?;
    let given: Vec<Given> = questions
        .iter()
        .zip(&rows)
        .map(|(q, (_, value, _))| match q {
            Some(q) => Given { subject: &q.subject, kind: q.kind, answer: q.answer.as_deref(), value },
            None => Given { subject: "", kind: Kind::Mcq, answer: None, value },
        })
        .collect();
    let (outcomes, score, max) = mark(&attempt.rules, &given);

    let mut tries = Vec::new();
    for ((q, (_, value, ms)), (outcome, marks)) in questions.iter().zip(&rows).zip(&outcomes) {
        let (q, right) = match (q, outcome) {
            (Some(q), Outcome::Right) => (q, true),
            (Some(q), Outcome::Wrong) => (q, false),
            _ => continue,
        };
        tries.push((q.id, q.unit_id, value, right, *marks, *ms));
    }
    sqlx::query(
        "INSERT INTO tries(user_id,qid,unit_id,value,is_right,marks,ms,at,attempt_id)
         SELECT ?1, value->>0, value->>1, value->>2, value->>3, value->>4, value->>5, ?2, ?3 FROM json_each(?4) ORDER BY key",
    )
    .bind(&attempt.user_id)
    .bind(at)
    .bind(&attempt.id)
    .bind(sqlx::types::Json(&tries))
    .execute(&mut *tx)
    .await?;
    let answers: Vec<(i64, bool)> = tries.iter().map(|(qid, _, _, right, ..)| (*qid, *right)).collect();
    record(&mut *tx, &attempt.user_id, &answers, ist_day(at)).await?;
    let right_n = answers.iter().filter(|(_, right)| *right).count();
    sqlx::query("UPDATE attempts SET submitted_at=?, score=?, max_score=?, right_n=?, wrong_n=? WHERE id=?")
        .bind(at)
        .bind(score)
        .bind(max)
        .bind(right_n as i64)
        .bind((answers.len() - right_n) as i64)
        .bind(&attempt.id)
        .execute(&mut *tx)
        .await?;
    Ok(())
}

pub fn routes() -> Router<Ctx> {
    Router::new()
        .route("/papers/{id}/start", post(start_paper))
        .route("/exam/{attempt}", get(exam_page))
        .route("/api/attempts/{id}/answers", post(save_answers))
        .route("/api/attempts/{id}/submit", post(submit_attempt))
}

pub(crate) fn exam_url(attempt: &str) -> String {
    format!("/exam/{attempt}")
}

pub(crate) fn result_url(attempt: &str) -> String {
    format!("/result/{attempt}")
}

async fn start_paper(State(ctx): State<Ctx>, user: User, Path(paper): Path<String>) -> Result<Redirect, Error> {
    Ok(Redirect::to(&exam_url(&start(&ctx, &user.id, &paper).await?)))
}

#[derive(Deserialize)]
struct Items {
    items: Vec<Item>,
}

async fn save_answers(
    State(ctx): State<Ctx>,
    user: User,
    Path(attempt): Path<String>,
    Checked(Json(body)): Checked<Json<Items>>,
) -> Result<Response, Error> {
    let saved = match save(&ctx, &user.id, &attempt, &body.items).await {
        Err(Error::Closed) => return Ok(closed(&attempt)),
        saved => saved?,
    };
    let deadline_at: i64 = sqlx::query_scalar("SELECT deadline_at FROM attempts WHERE id=?").bind(&attempt).fetch_one(&ctx.db).await?;
    let saved: Vec<_> = saved.iter().map(|(qid, seq)| json!({ "qid": qid, "seq": seq })).collect();
    let mut reply = json!({ "saved": saved, "now": ctx.clock.now(), "deadline_at": deadline_at });
    // Another device may have answered since, so a page that only asks gets everything stored.
    if body.items.is_empty() {
        let stored: Vec<Stored> =
            sqlx::query_as("SELECT qid, value, marked, ms, seq FROM answers WHERE attempt_id=? AND seq>0 ORDER BY qid").bind(&attempt).fetch_all(&ctx.db).await?;
        let stored = stored.iter().map(|a| json!({ "qid": a.qid, "seq": a.seq, "value": a.value, "marked": a.marked, "ms": a.ms }));
        reply["answers"] = stored.collect();
    }
    Ok(Json(reply).into_response())
}

async fn submit_attempt(
    State(ctx): State<Ctx>,
    user: User,
    Path(attempt): Path<String>,
    Checked(Json(body)): Checked<Json<Items>>,
) -> Result<Response, Error> {
    match submit(&ctx, &user.id, &attempt, &body.items).await {
        Err(Error::Closed) => Ok(closed(&attempt)),
        done => done.map(|()| Json(json!({ "result_url": result_url(&attempt) })).into_response()),
    }
}

fn closed(attempt: &str) -> Response {
    (StatusCode::CONFLICT, Json(json!({ "error": CLOSED, "code": "closed", "result_url": result_url(attempt) }))).into_response()
}

#[derive(Template)]
#[template(path = "exam.html")]
struct ExamPage<'a> {
    page: Page<'a>,
    maths: bool,
    title: &'a str,
    data: ExamData<'a>,
}

/// What the exam script starts from. It must never hold an answer or a solution.
#[derive(Serialize)]
struct ExamData<'a> {
    attempt: &'a str,
    now: i64,
    deadline_at: i64,
    num_max: Option<usize>,
    questions: Vec<ExamQuestion<'a>>,
    answers: BTreeMap<i64, Stored>,
}

#[derive(Serialize)]
struct ExamQuestion<'a> {
    id: i64,
    subject: &'a str,
    kind: Kind,
    scored: bool,
    stem: String,
    options: Vec<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Stored {
    #[serde(skip)]
    qid: i64,
    value: String,
    marked: bool,
    ms: i64,
    seq: i64,
}

/// A question the bank no longer has keeps its place, next to the subject before it.
fn exam_questions<'a>(ids: &[i64], questions: &'a [Option<Question>], figures: &Figures) -> Vec<ExamQuestion<'a>> {
    let mut subject = questions.iter().flatten().next().map_or("", |q| &q.subject);
    ids.iter()
        .zip(questions)
        .map(|(id, q)| {
            let Some(q) = q else {
                let stem = GONE.into();
                return ExamQuestion { id: *id, subject, kind: Kind::Mcq, scored: false, stem, options: Vec::new() };
            };
            subject = &q.subject;
            ExamQuestion {
                id: q.id,
                subject,
                kind: q.kind,
                scored: q.answer.is_some(),
                stem: rich(&q.stem, figures),
                options: q.options.iter().map(|option| rich(option, figures)).collect(),
            }
        })
        .collect()
}

async fn exam_page(State(ctx): State<Ctx>, user: User, Path(id): Path<String>) -> Result<Response, Error> {
    let now = ctx.clock.now();
    let attempt = Attempt::of(&ctx.db, &user.id, &id).await?;
    if !attempt.takes_answers(now) {
        close_if_overdue(&ctx, &id, now).await?;
        return Ok(Redirect::to(&result_url(&id)).into_response());
    }
    let ids: Vec<i64> = sqlx::query_scalar("SELECT qid FROM paper_questions WHERE paper_id=? ORDER BY ord").bind(&attempt.paper_id).fetch_all(&ctx.db).await?;
    let questions = paper_questions(&ctx.db, &ids).await?;
    let answers: Vec<Stored> = sqlx::query_as("SELECT qid, value, marked, ms, seq FROM answers WHERE attempt_id=?").bind(&id).fetch_all(&ctx.db).await?;
    let data = ExamData {
        attempt: &id,
        now: ctx.clock.now(),
        deadline_at: attempt.deadline_at,
        num_max: attempt.rules.num_max,
        questions: exam_questions(&ids, &questions, &ctx.figures),
        answers: answers.into_iter().map(|answer| (answer.qid, answer)).collect(),
    };
    let html = ExamPage { page: user.page(&ctx, "papers"), maths: questions.iter().flatten().any(has_maths), title: &attempt.title, data }.render()?;
    Ok(Html(html).into_response())
}
