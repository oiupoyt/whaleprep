use askama::Template;
use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde::Serialize;
use sqlx::types::Json as SqlJson;

use crate::Ctx;
use crate::auth::Viewer;
use crate::bank::{Exam, Question, held, rich, units_for};
use crate::error::{Checked, Error};
use crate::practice::{Asked, mark_answer};
use crate::web::{ExamQuery, NeetPapers, Page, Subject, by_subject};

const QUESTIONS: usize = 10;

#[derive(Serialize)]
struct GuestUnit {
    id: i64,
    name: String,
    subject: String,
}

#[derive(Serialize)]
struct GuestData {
    units: Vec<GuestUnit>,
    exam: Exam,
}

struct Choice {
    unit_id: i64,
    name: String,
}

#[derive(Template)]
#[template(path = "guest.html")]
struct GuestHome<'a> {
    page: Page<'a>,
    data: GuestData,
}

#[derive(Template)]
#[template(path = "guest_start.html")]
struct GuestStart<'a> {
    page: Page<'a>,
    subjects: Vec<Subject<Choice>>,
    data: GuestData,
}

#[derive(Serialize)]
struct SessionData {
    units: Vec<GuestUnit>,
    unit: Option<i64>,
    retry: bool,
    exam: Exam,
    map_url: String,
    again_url: Option<String>,
}

#[derive(Template)]
#[template(path = "guest_practice.html")]
struct GuestSession<'a> {
    page: Page<'a>,
    title: String,
    data: SessionData,
}

#[derive(Template)]
#[template(path = "guest_papers.html")]
struct GuestPapers<'a> {
    page: Page<'a>,
}

#[derive(Deserialize, Default)]
struct PracticeQuery {
    unit: Option<String>,
    retry: Option<String>,
    exam: Option<String>,
}

fn catalogue(units: Vec<crate::bank::Unit>) -> Vec<GuestUnit> {
    units.into_iter().map(|unit| GuestUnit { id: unit.id, name: unit.name, subject: unit.subject }).collect()
}

pub(super) fn routes() -> Router<Ctx> {
    Router::new()
        .route("/guest", get(home_page))
        .route("/guest/practice", get(practice_page))
        .route("/guest/papers", get(papers_page))
        .route("/api/guest/units/{id}", get(unit_questions))
        .route("/api/guest/questions", get(questions))
        .route("/api/guest/mark", post(mark))
}

async fn home_page(State(ctx): State<Ctx>, viewer: Viewer, Query(query): Query<ExamQuery>) -> Result<Response, Error> {
    if viewer.user.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let exam = Exam::of(query.exam.as_deref());
    let data = GuestData { units: catalogue(units_for(&ctx, exam).await?), exam };
    let page = GuestHome { page: viewer.guest_page(&ctx, "voyage").with_exam(exam), data };
    Ok(Html(page.render()?).into_response())
}

async fn papers_page(State(ctx): State<Ctx>, viewer: Viewer, Query(query): Query<ExamQuery>) -> Result<Response, Error> {
    if viewer.user.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let exam = Exam::of(query.exam.as_deref());
    if exam == Exam::Neet {
        let page = NeetPapers { page: viewer.guest_page(&ctx, "papers").with_exam(exam) };
        return Ok(Html(page.render()?).into_response());
    }
    let page = GuestPapers { page: viewer.guest_page(&ctx, "papers").with_exam(exam) };
    Ok(Html(page.render()?).into_response())
}

async fn practice_page(State(ctx): State<Ctx>, viewer: Viewer, Query(query): Query<PracticeQuery>) -> Result<Response, Error> {
    if viewer.user.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let asked = Exam::of(query.exam.as_deref());
    if query.unit.is_none() && query.retry.is_none() {
        let all = units_for(&ctx, asked).await?;
        let subjects = by_subject(all.iter().map(|unit| (unit.subject.clone(), Choice { unit_id: unit.id, name: unit.name.clone() })));
        let data = GuestData { units: catalogue(all), exam: asked };
        let page = GuestStart { page: viewer.guest_page(&ctx, "practice").with_exam(asked), subjects, data };
        return Ok(Html(page.render()?).into_response());
    }
    let (unit, retry, title, exam) = match query.unit.as_deref() {
        Some(raw) => {
            let id: i64 = raw.parse().map_err(|_| Error::NotFound)?;
            let mut all = units_for(&ctx, Exam::Main).await?;
            all.extend(units_for(&ctx, Exam::Advanced).await?);
            all.extend(units_for(&ctx, Exam::Neet).await?);
            let found = all.iter().find(|unit| unit.id == id).ok_or(Error::NotFound)?;
            (Some(id), false, found.name.clone(), found.exam)
        }
        None => (None, true, "Mistakes".to_string(), asked),
    };
    let all = units_for(&ctx, exam).await?;
    let map_url = match exam {
        Exam::Main => "/guest".into(),
        Exam::Advanced => "/guest?exam=advanced".into(),
        Exam::Neet => "/guest?exam=neet".into(),
    };
    let again_url = unit.map(|unit| match exam {
        Exam::Main => format!("/guest/practice?unit={unit}"),
        Exam::Advanced => format!("/guest/practice?unit={unit}&exam=advanced"),
        Exam::Neet => format!("/guest/practice?unit={unit}&exam=neet"),
    });
    let data = SessionData { units: catalogue(all), unit, retry, exam, map_url, again_url };
    let page = GuestSession { page: viewer.guest_page(&ctx, "practice").with_exam(exam), title, data };
    Ok(Html(page.render()?).into_response())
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
            source: question.source(),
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
    let question: Option<Question> = sqlx::query_as(
        "SELECT q.id, u.id AS unit_id, u.name AS unit, u.subject, q.kind, q.stem, q.options, q.answer, q.solution, q.difficulty, q.year, p.date, p.shift, q.source_label
         FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id
         LEFT JOIN bank.papers p ON p.id=q.paper_id
         WHERE q.id=? AND q.in_syllabus=1 AND q.answer IS NOT NULL",
    )
    .bind(body.qid)
    .fetch_optional(&ctx.db)
    .await?;
    let question = question.ok_or(Error::NotFound)?;
    let answer = question.answer.clone().ok_or(Error::NotFound)?;
    let (right, marks) = mark_answer(&question, &body.value)?;
    Ok(Json(Marked { right, answer, solution_html: rich(&question.solution, &ctx.figures), marks, unit_id: question.unit_id }))
}
