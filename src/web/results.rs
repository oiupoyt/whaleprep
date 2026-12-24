use std::collections::HashMap;

use askama::Template;
use axum::Router;
use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::get;
use serde::Serialize;

use crate::attempts::{Attempt, GONE, exam_url, finished};
use crate::auth::User;
use crate::bank::{Kind, Question, Track, held, rich, units_for};
use crate::error::Error;
use crate::marking::CURRENT;
use crate::papers::share_url;
use crate::time::ist_date;
use crate::web::Page;
use crate::{App, Ctx};

pub(super) fn routes() -> Router<Ctx> {
    Router::new().route("/result/{attempt}", get(result_page))
}

#[derive(Template)]
#[template(path = "result.html")]
struct ResultPage<'a> {
    page: Page<'a>,
    title: &'a str,
    taken_on: String,
    score: i64,
    max_score: i64,
    right: usize,
    wrong: usize,
    blank: usize,
    not_marked: usize,
    actions: Vec<Action>,
    subjects: Vec<Row>,
    chapters: Vec<Row>,
    share_url: String,
    data: ResultData<'a>,
}

/// Something to practise because of this paper.
struct Action {
    unit_id: i64,
    unit: String,
    reason: String,
}

/// Totals for a subject or a unit.
struct Row {
    name: String,
    right: usize,
    wrong: usize,
    blank: usize,
    marks: i64,
    /// Marks the wrong answers missed, counting what was taken away.
    lost: i64,
    unit_id: Option<i64>,
}

#[derive(Serialize)]
struct ResultData<'a> {
    attempt: &'a str,
    num_max: Option<usize>,
    questions: Vec<Asked>,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Right,
    Wrong,
    Blank,
    NotMarked,
}

#[derive(Serialize)]
struct Asked {
    id: i64,
    source: String,
    #[serde(skip)]
    unit_id: Option<i64>,
    subject: String,
    unit: String,
    kind: Kind,
    stem: String,
    options: Vec<String>,
    value: String,
    answer: Option<String>,
    outcome: Outcome,
    marks: i64,
    solution: String,
}

async fn result_page(State(ctx): State<Ctx>, user: User, Path(id): Path<String>) -> Result<Response, Error> {
    let Some(attempt) = finished(&ctx, &user.id, &id).await? else {
        return Ok(Redirect::to(&exam_url(&id)).into_response());
    };
    let (score, max_score, share): (i64, i64, String) =
        sqlx::query_as("SELECT a.score, a.max_score, p.share FROM attempts a JOIN papers p ON p.id=a.paper_id WHERE a.id=?").bind(&id).fetch_one(&ctx.db).await?;
    let questions = asked(&ctx, &attempt).await?;
    let total = |outcome| questions.iter().filter(|q| q.outcome == outcome).count();
    let chapters = rows(&questions, |q| (q.unit_id, &q.unit));
    let page = ResultPage {
        page: user.page(&ctx, "papers"),
        title: &attempt.title,
        taken_on: attempt.submitted_at.map(ist_date).unwrap_or_default(),
        score,
        max_score,
        right: total(Outcome::Right),
        wrong: total(Outcome::Wrong),
        blank: total(Outcome::Blank),
        not_marked: total(Outcome::NotMarked),
        actions: actions(&ctx, &chapters, user.track).await?,
        subjects: rows(&questions, |q| (None, &q.subject)),
        chapters,
        share_url: share_url(&share),
        data: ResultData { attempt: &attempt.id, num_max: attempt.rules.num_max, questions },
    };
    Ok(Html(page.render()?).into_response())
}

/// Every question of the paper as it was marked. Marks come from what was stored then, never from
/// today's bank, so a corrected answer cannot contradict the score.
async fn asked(app: &App, attempt: &Attempt) -> Result<Vec<Asked>, Error> {
    let given: Vec<(i64, String)> = sqlx::query_as(
        "SELECT p.qid, a.value FROM paper_questions p JOIN answers a ON a.attempt_id=? AND a.qid=p.qid WHERE p.paper_id=? ORDER BY p.ord",
    )
    .bind(&attempt.id)
    .bind(&attempt.paper_id)
    .fetch_all(&app.db)
    .await?;
    let tries: Vec<(i64, bool, i64, i64)> =
        sqlx::query_as("SELECT qid, is_right, marks, unit_id FROM tries WHERE attempt_id=?").bind(&attempt.id).fetch_all(&app.db).await?;
    let tries: HashMap<i64, (bool, i64, i64)> = tries.into_iter().map(|(qid, right, marks, unit)| (qid, (right, marks, unit))).collect();
    let names: HashMap<i64, String> = sqlx::query_as("SELECT id, name FROM bank.units").fetch_all(&app.db).await?.into_iter().collect();
    let ids: Vec<i64> = given.iter().map(|(qid, _)| *qid).collect();
    let mut bank: HashMap<i64, Question> = held(&app.db, &ids).await?.into_iter().map(|q| (q.id, q)).collect();

    // A question the bank no longer has keeps its place, next to the subject before it.
    let mut subject = ids.iter().find_map(|id| bank.get(id)).map(|q| q.subject.clone()).unwrap_or_default();
    let asked = given.into_iter().map(|(id, value)| {
        let question = bank.remove(&id);
        let has_answer = question.as_ref().is_some_and(|q| q.answer.is_some());
        let (outcome, marks) = match tries.get(&id) {
            Some((true, marks, _)) => (Outcome::Right, *marks),
            Some((false, marks, _)) => (Outcome::Wrong, *marks),
            None if value.is_empty() && has_answer => (Outcome::Blank, 0),
            None => (Outcome::NotMarked, 0),
        };
        let Some(q) = question else {
            let unit_id = tries.get(&id).map(|(.., unit)| *unit);
            let unit = unit_id.and_then(|unit| names.get(&unit).cloned()).unwrap_or_else(|| "No longer available".into());
            let (stem, subject) = (GONE.into(), subject.clone());
            return Asked { id, source: String::new(), unit_id, subject, unit, kind: Kind::Mcq, stem, options: Vec::new(), value, answer: None, outcome, marks, solution: String::new() };
        };
        subject.clone_from(&q.subject);
        Asked {
            id,
            source: q.source(),
            unit_id: Some(q.unit_id),
            subject: q.subject,
            unit: q.unit,
            kind: q.kind,
            stem: rich(&q.stem, &app.figures),
            options: q.options.iter().map(|option| rich(option, &app.figures)).collect(),
            value,
            // It may have been verified since, but it was not marked by this.
            answer: q.answer.filter(|_| outcome != Outcome::NotMarked),
            outcome,
            marks,
            solution: rich(&q.solution, &app.figures),
        }
    });
    Ok(asked.collect())
}

/// Adds up the questions in each group, in the order of the paper. A group is a unit, by id because
/// two subjects may use one name, or a subject.
fn rows(questions: &[Asked], group: impl Fn(&Asked) -> (Option<i64>, &String)) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for q in questions.iter().filter(|q| q.unit_id.is_some()) {
        let (unit_id, name) = group(q);
        let at = rows.iter().position(|row| (row.unit_id, &row.name) == (unit_id, name)).unwrap_or_else(|| {
            rows.push(Row { name: name.clone(), right: 0, wrong: 0, blank: 0, marks: 0, lost: 0, unit_id });
            rows.len() - 1
        });
        let row = &mut rows[at];
        row.marks += q.marks;
        match q.outcome {
            Outcome::Right => row.right += 1,
            Outcome::Wrong => {
                row.wrong += 1;
                row.lost += i64::from(CURRENT.right) - q.marks;
            }
            Outcome::Blank => row.blank += 1,
            Outcome::NotMarked => {}
        }
    }
    rows
}

/// The three units that cost most marks, leaving out any that cannot be practised.
async fn actions(app: &App, chapters: &[Row], track: Track) -> Result<Vec<Action>, Error> {
    let offered: Vec<i64> = units_for(app, track.default_exam()).await?.iter().map(|unit| unit.id).collect();
    let mut costly: Vec<(i64, &Row)> = chapters.iter().filter(|row| row.wrong > 0).filter_map(|row| Some((row.unit_id?, row))).collect();
    costly.retain(|(unit_id, _)| offered.contains(unit_id));
    costly.sort_by_key(|(_, row)| -row.lost);
    let action = |(unit_id, row): (i64, &Row)| Action { unit_id, unit: row.name.clone(), reason: format!("{} wrong here, which cost {} marks.", row.wrong, row.lost) };
    Ok(costly.into_iter().take(3).map(action).collect())
}
