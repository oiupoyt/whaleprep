use askama::Template;
use axum::response::{Html, IntoResponse, Response};
use serde::Serialize;

use crate::App;
use crate::auth::Viewer;
use crate::bank::{Kind, has_maths, questions, rich};
use crate::error::Error;
use crate::papers::real_papers;
use crate::web::Page;

/// 12 April 2019, evening: a gas doing 10 J of work at constant pressure. Short, no figure, and its
/// worked solution stands on its own.
const SAMPLE: i64 = 7428;

/// What visitors see. It comes from the bank, which does not change while the server runs.
#[derive(Clone)]
pub struct Front {
    sample: Sample,
    maths: bool,
    sample_from: String,
    questions: String,
    advanced: String,
    neet: String,
    papers: String,
    years: String,
}

/// The one place a page holds an answer before it is asked for: a visitor's tries are not stored.
#[derive(Clone, Serialize)]
struct Sample {
    id: i64,
    subject: String,
    unit: String,
    kind: Kind,
    stem: String,
    options: Vec<String>,
    answer: String,
    solution: String,
}

#[derive(Template)]
#[template(path = "landing.html")]
struct LandingPage<'a> {
    page: Page<'a>,
    maths: bool,
    sample: &'a Sample,
    sample_from: &'a str,
    questions: &'a str,
    advanced: &'a str,
    neet: &'a str,
    papers: &'a str,
    years: &'a str,
}

pub(super) async fn landing(app: &App, viewer: &Viewer) -> Result<Response, Error> {
    let front = app.front.get_or_try_init(|| load(app)).await?;
    let page = LandingPage {
        page: viewer.page(app, ""),
        maths: front.maths,
        sample: &front.sample,
        sample_from: &front.sample_from,
        questions: &front.questions,
        advanced: &front.advanced,
        neet: &front.neet,
        papers: &front.papers,
        years: &front.years,
    };
    Ok(Html(page.render()?).into_response())
}

async fn load(app: &App) -> Result<Front, Error> {
    let (count, first, last): (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), min(q.year), max(q.year) FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id
         JOIN bank.units u ON u.id=t.unit_id WHERE u.exam='main' AND q.in_syllabus=1 AND q.answer IS NOT NULL",
    )
    .fetch_one(&app.db)
    .await?;
    let advanced: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id
         JOIN bank.units u ON u.id=t.unit_id WHERE u.exam='advanced' AND q.in_syllabus=1 AND q.answer IS NOT NULL",
    )
    .fetch_one(&app.db)
    .await?;
    let neet: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id
         JOIN bank.units u ON u.id=t.unit_id WHERE u.exam='neet' AND q.in_syllabus=1 AND q.answer IS NOT NULL",
    )
    .fetch_one(&app.db)
    .await?;
    // Another question stands in when this bank does not have the chosen one.
    let (id, paper): (i64, i64) = sqlx::query_as(
        "SELECT q.id, p.id FROM bank.questions q JOIN bank.papers p ON p.id=q.paper_id
         JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id
         WHERE u.exam='main' AND p.published=1 AND q.kind='MCQ' AND q.answer IS NOT NULL AND q.in_syllabus=1
         AND q.stem||q.options||q.solution NOT LIKE '%<img%' ORDER BY q.id<>?, q.id LIMIT 1",
    )
    .bind(SAMPLE)
    .fetch_optional(&app.db)
    .await?
    .ok_or_else(|| anyhow::anyhow!("the bank has no question to show on the front page"))?;
    let papers = real_papers(app).await?;
    let from = papers.iter().find(|p| p.id == paper).ok_or_else(|| anyhow::anyhow!("paper {paper} is not published"))?;
    let question = questions(&app.db, &[id]).await?.remove(0);
    Ok(Front {
        maths: has_maths(&question),
        sample_from: format!("JEE Main, {}", from.when()),
        questions: grouped(count),
        advanced: grouped(advanced),
        neet: grouped(neet),
        papers: grouped(papers.len() as i64),
        years: format!("{first} to {last}"),
        sample: Sample {
            id,
            subject: question.subject,
            unit: question.unit,
            kind: question.kind,
            stem: rich(&question.stem, &app.figures),
            options: question.options.iter().map(|option| rich(option, &app.figures)).collect(),
            answer: question.answer.unwrap_or_default(),
            solution: rich(&question.solution, &app.figures),
        },
    })
}

/// 8742 as "8,742".
fn grouped(n: i64) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", grouped(n / 1000), n % 1000) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn large_numbers_get_commas() {
        assert_eq!([0, 999, 1000, 8742, 1_002_003].map(super::grouped), ["0", "999", "1,000", "8,742", "1,002,003"]);
    }
}
