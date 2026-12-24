use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use serde::Deserialize;
use serde::Serialize;
use sqlx::types::Json as SqlJson;

use crate::Ctx;
use crate::bank::{held, rich};
use crate::error::{Checked, Error};
use crate::practice::{Asked, mark_answer};

const QUESTIONS: usize = 10;

pub(super) fn routes() -> Router<Ctx> {
    Router::new()
        .route("/api/guest/units/{id}", get(unit_questions))
        .route("/api/guest/questions", get(questions))
        .route("/api/guest/mark", post(mark))
}

async fn unit_questions(State(ctx): State<Ctx>, Path(id): Path<String>) -> Result<Json<Vec<i64>>, Error> {
    let unit: i64 = id.parse().map_err(|_| Error::NotFound)?;
    let known: i64 = sqlx::query_scalar("SELECT count(*) FROM bank.units WHERE id=?").bind(unit).fetch_one(&ctx.db).await?;
    if known == 0 {
        return Err(Error::NotFound);
    }
    let ids = sqlx::query_scalar(
        "SELECT q.id FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id
         WHERE t.unit_id=? AND q.in_syllabus=1 AND q.answer IS NOT NULL ORDER BY q.id",
    )
    .bind(unit)
    .fetch_all(&ctx.db)
    .await?;
    Ok(Json(ids))
}

#[derive(Deserialize)]
struct Ids {
    ids: Option<String>,
}

async fn questions(State(ctx): State<Ctx>, Query(query): Query<Ids>) -> Result<Json<Vec<Asked>>, Error> {
    let raw = query.ids.unwrap_or_default();
    let ids: Vec<i64> = if raw.trim().is_empty() {
        Vec::new()
    } else {
        raw.split(',')
            .map(|part| part.trim().parse().map_err(|_| Error::BadInput("Give question ids separated by commas.".into())))
            .collect::<Result<_, _>>()?
    };
    let ids = &ids[..ids.len().min(QUESTIONS)];
    let usable: Vec<i64> = sqlx::query_scalar(
        "SELECT w.value FROM json_each(?) w JOIN bank.questions q ON q.id=w.value
         WHERE q.in_syllabus=1 AND q.answer IS NOT NULL ORDER BY w.key",
    )
    .bind(SqlJson(ids))
    .fetch_all(&ctx.db)
    .await?;
    let asked = held(&ctx.db, &usable)
        .await?
        .into_iter()
        .map(|question| Asked {
            id: question.id,
            subject: question.subject,
            unit: question.unit,
            kind: question.kind,
            stem: rich(&question.stem, &ctx.figures),
            options: question.options.iter().map(|option| rich(option, &ctx.figures)).collect(),
        })
        .collect();
    Ok(Json(asked))
}

#[derive(Deserialize)]
struct Given {
    qid: i64,
    value: String,
}

#[derive(Serialize)]
struct Marked {
    right: bool,
    answer: String,
    solution_html: String,
    marks: i64,
    unit_id: i64,
}

async fn mark(State(ctx): State<Ctx>, Checked(Json(body)): Checked<Json<Given>>) -> Result<Json<Marked>, Error> {
    let question = held(&ctx.db, &[body.qid]).await?.pop().ok_or(Error::NotFound)?;
    let answer = question.answer.clone().ok_or(Error::NotFound)?;
    let (right, marks) = mark_answer(&question, &body.value)?;
    Ok(Json(Marked { right, answer, solution_html: rich(&question.solution, &ctx.figures), marks, unit_id: question.unit_id }))
}
