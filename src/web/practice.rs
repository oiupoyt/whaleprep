use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::response::{Html, Redirect};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::Ctx;
use crate::auth::User;
use crate::error::{Checked, Error};
use crate::practice::{Marked, Session, Source, answer, begin, give_reason, session};
use crate::progress::{Next, due, overview_for};
use crate::web::{ExamQuery, Page, Subject, by_subject};

const QUESTIONS: usize = 10;
const STAGES: [&str; 5] = ["Not started", "Sandbar", "Greenery", "Hills", "Lighthouse lit"];

pub(super) fn routes() -> Router<Ctx> {
    Router::new()
        .route("/practice", get(start_page).post(start))
        .route("/practice/{id}", get(session_page))
        .route("/api/practice/{id}/answer", post(send_answer))
        .route("/api/tries/{id}/reason", post(send_reason))
}

struct Choice {
    unit_id: i64,
    name: String,
    stage_name: &'static str,
    accuracy: Option<u8>,
}

#[derive(Template)]
#[template(path = "practice_start.html")]
struct StartPage<'a> {
    page: Page<'a>,
    subjects: Vec<Subject<Choice>>,
    next: Next,
    due: i64,
}

async fn start_page(State(ctx): State<Ctx>, user: User, Query(query): Query<ExamQuery>) -> Result<Html<String>, Error> {
    let exam = user.track.exam(query.exam.as_deref());
    let map = overview_for(&ctx, &user.id, exam).await?;
    let choices = map.islands.into_iter().map(|island| {
        let stage_name = STAGES[usize::from(island.stage).min(STAGES.len() - 1)];
        (island.subject, Choice { unit_id: island.unit_id, name: island.name, stage_name, accuracy: island.accuracy })
    });
    let page = StartPage { page: user.page(&ctx, "practice").with_exam(exam), subjects: by_subject(choices), next: map.next, due: due(&ctx, &user.id, user.track).await? };
    Ok(Html(page.render()?))
}

#[derive(Deserialize)]
struct Start {
    unit: Option<i64>,
    source: Option<String>,
}

async fn start(State(ctx): State<Ctx>, user: User, Checked(Form(form)): Checked<Form<Start>>) -> Result<Redirect, Error> {
    let (source, count) = match (form.unit, form.source.as_deref()) {
        (Some(unit), _) => (Source::Unit(unit), QUESTIONS),
        (None, Some("next")) => (Source::Next, QUESTIONS),
        (None, Some("retry")) => match due(&ctx, &user.id, user.track).await? {
            0 => return Ok(Redirect::to("/mistakes")),
            // The button promises every one of them.
            due => (Source::Retry, due as usize),
        },
        _ => return Err(Error::BadInput("Pick a chapter to practise.".into())),
    };
    Ok(Redirect::to(&format!("/practice/{}", begin(&ctx, &user.id, source, count).await?)))
}

#[derive(Template)]
#[template(path = "practice.html")]
struct SessionPage<'a> {
    page: Page<'a>,
    title: &'a str,
    maths: bool,
    data: &'a Session,
}

async fn session_page(State(ctx): State<Ctx>, user: User, Path(id): Path<String>) -> Result<Html<String>, Error> {
    let session = session(&ctx, &user.id, &id).await?;
    let html = SessionPage { page: user.page(&ctx, "practice").with_exam(session.exam), title: &session.title, maths: session.maths, data: &session }.render()?;
    Ok(Html(html))
}

#[derive(Deserialize)]
struct Answer {
    qid: i64,
    value: String,
    ms: i64,
}

async fn send_answer(State(ctx): State<Ctx>, user: User, Path(id): Path<String>, Checked(Json(body)): Checked<Json<Answer>>) -> Result<Json<Marked>, Error> {
    Ok(Json(answer(&ctx, &user.id, &id, body.qid, &body.value, body.ms).await?))
}

#[derive(Deserialize)]
struct Reason {
    reason: String,
}

async fn send_reason(State(ctx): State<Ctx>, user: User, Path(id): Path<String>, Checked(Json(body)): Checked<Json<Reason>>) -> Result<Json<serde_json::Value>, Error> {
    give_reason(&ctx, &user.id, id.parse().map_err(|_| Error::NotFound)?, &body.reason).await?;
    Ok(Json(serde_json::json!({})))
}
