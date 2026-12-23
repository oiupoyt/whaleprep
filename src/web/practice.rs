use askama::Template;
use axum::extract::{Form, Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::Ctx;
use crate::auth::User;
use crate::error::{Checked, Error};
use crate::practice::{Feedback, Session, Source, answer, begin, give_reason, session};
use crate::progress::{Next, due, overview};
use crate::web::{Page, Subject, by_subject};

const QUESTIONS: usize = 10;
/// The button promises every mistake that is due; this only keeps a huge backlog loadable.
const MOST_RETRIES: usize = 50;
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

async fn start_page(State(ctx): State<Ctx>, user: User) -> Result<Html<String>, Error> {
    let map = overview(&ctx, &user.id).await?;
    let choices = map.islands.into_iter().map(|island| {
        let stage_name = STAGES[usize::from(island.stage).min(STAGES.len() - 1)];
        (island.subject, Choice { unit_id: island.unit_id, name: island.name, stage_name, accuracy: island.accuracy })
    });
    let page = StartPage { page: user.page(&ctx, "practice"), subjects: by_subject(choices), next: map.next, due: due(&ctx, &user.id).await? };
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
        (None, Some("retry")) if due(&ctx, &user.id).await? == 0 => return Ok(Redirect::to("/mistakes")),
        (None, Some("retry")) => (Source::Retry, MOST_RETRIES),
        _ => return Err(Error::BadInput("Pick a chapter to practise.".into())),
    };
    Ok(Redirect::to(&format!("/practice/{}", begin(&ctx, &user.id, source, count).await?)))
}

#[derive(Template)]
#[template(path = "practice.html")]
struct SessionPage<'a> {
    page: Page<'a>,
    title: &'a str,
    data: &'a Session,
}

async fn session_page(State(ctx): State<Ctx>, user: User, Path(id): Path<String>) -> Result<Response, Error> {
    let session = session(&ctx, &user.id, &id).await?;
    let html = SessionPage { page: user.page(&ctx, "practice"), title: &session.title, data: &session }.render()?;
    // Back must show the answers given since.
    Ok(([(CACHE_CONTROL, "no-store")], Html(html)).into_response())
}

#[derive(Deserialize)]
struct Answer {
    qid: i64,
    value: String,
    ms: i64,
}

async fn send_answer(State(ctx): State<Ctx>, user: User, Path(id): Path<String>, Checked(Json(body)): Checked<Json<Answer>>) -> Result<Json<Feedback>, Error> {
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
