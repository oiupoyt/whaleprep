use askama::Template;
use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;

use crate::auth::{User, Viewer};
use crate::bank::{Exam, units};
use crate::error::{Checked, Error};
use crate::papers::real_papers;
use crate::progress::{self, Island, Next, in_days, mistakes, overview_for};
use crate::web::{ExamQuery, Page, Subject, by_subject, front};
use crate::{App, Ctx};

pub(super) fn routes() -> Router<Ctx> {
    Router::new()
        .route("/", get(home))
        .route("/welcome", post(welcome))
        .route("/mistakes", get(mistakes_page))
        .route("/api/me", get(me))
}

async fn home(State(ctx): State<Ctx>, viewer: Viewer, Query(query): Query<ExamQuery>) -> Result<Response, Error> {
    let Some(user) = &viewer.user else {
        return front::landing(&ctx, &viewer).await;
    };
    let is_new: bool =
        sqlx::query_scalar("SELECT NOT welcomed AND NOT EXISTS(SELECT 1 FROM tries WHERE user_id=?1) FROM users WHERE id=?1").bind(&user.id).fetch_one(&ctx.db).await?;
    if is_new { welcome_page(&ctx, user, StatusCode::OK, "", None).await } else { voyage(&ctx, user, Exam::of(query.exam.as_deref())).await }
}

#[derive(Serialize)]
struct VoyageData<'a> {
    islands: Vec<Island>,
    next: &'a Next,
    current: Option<i64>,
    exam: Exam,
}

struct Week {
    done: i64,
    goal: i64,
    /// One square for each day of the goal, true once it is reached.
    days: Vec<bool>,
}

struct Suggested {
    title: String,
}

#[derive(Template)]
#[template(path = "voyage.html")]
struct VoyagePage<'a> {
    page: Page<'a>,
    data: VoyageData<'a>,
    next: &'a Next,
    week: Week,
    due: i64,
    paper: Option<Suggested>,
}

async fn voyage(ctx: &App, user: &User, exam: Exam) -> Result<Response, Error> {
    let map = overview_for(ctx, &user.id, exam).await?;
    let (done, goal) = progress::week(ctx, &user.id).await?;
    let page = VoyagePage {
        page: user.page(ctx, "voyage").with_exam(exam),
        data: VoyageData { islands: map.islands, next: &map.next, current: map.current, exam },
        next: &map.next,
        week: Week { done, goal, days: (0..goal).map(|day| day < done).collect() },
        due: progress::due(ctx, &user.id).await?,
        paper: next_paper(ctx, &user.id).await?,
    };
    Ok(Html(page.render()?).into_response())
}

/// The newest real paper the student has not opened.
async fn next_paper(ctx: &App, user: &str) -> Result<Option<Suggested>, Error> {
    let opened: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT p.bank_paper_id FROM attempts a JOIN papers p ON p.id=a.paper_id WHERE a.user_id=? AND p.bank_paper_id IS NOT NULL")
        .bind(user)
        .fetch_all(&ctx.db)
        .await?;
    let paper = real_papers(ctx).await?.into_iter().find(|paper| !opened.contains(&paper.id));
    Ok(paper.map(|paper| Suggested { title: paper.when() }))
}

struct Choice {
    unit_id: i64,
    name: String,
    grade: i64,
}

#[derive(Template)]
#[template(path = "welcome.html")]
struct WelcomePage<'a> {
    page: Page<'a>,
    subjects: Vec<Subject<Choice>>,
    /// Picked before the page came back with a problem, or empty.
    class: &'a str,
    problem: Option<&'a str>,
}

async fn welcome_page(ctx: &App, user: &User, status: StatusCode, class: &str, problem: Option<&str>) -> Result<Response, Error> {
    let choices = units(ctx).await?.into_iter().map(|unit| (unit.subject, Choice { unit_id: unit.id, name: unit.name, grade: unit.grade }));
    let page = WelcomePage { page: user.page(ctx, "voyage"), subjects: by_subject(choices), class, problem };
    Ok((status, Html(page.render()?)).into_response())
}

/// Saves the student's class and the one to three units they have studied, or only the class if they skip.
async fn welcome(State(ctx): State<Ctx>, user: User, Checked(Form(fields)): Checked<Form<Vec<(String, String)>>>) -> Result<Response, Error> {
    let all = |name: &str| fields.iter().filter(move |(field, _)| field == name).map(|(_, value)| value.as_str()).collect::<Vec<_>>();
    let class = all("class").into_iter().find(|class| ["11", "12", "done"].contains(class));
    let skipped = !all("skip").is_empty();
    let offered: Vec<String> = units(&ctx).await?.iter().map(|unit| unit.id.to_string()).collect();
    let mut chosen = all("unit");
    chosen.sort();
    chosen.dedup();
    if skipped {
        chosen.clear();
    } else if !(1..=3).contains(&chosen.len()) || !chosen.iter().all(|unit| offered.iter().any(|offer| offer == unit)) {
        return welcome_page(&ctx, &user, StatusCode::UNPROCESSABLE_ENTITY, class.unwrap_or_default(), Some("Pick one to three chapters.")).await;
    }

    let mut tx = ctx.write().await?;
    sqlx::query("UPDATE users SET class=?, welcomed=1 WHERE id=?").bind(class).bind(&user.id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM start_units WHERE user_id=?").bind(&user.id).execute(&mut *tx).await?;
    for unit in chosen {
        sqlx::query("INSERT INTO start_units(user_id,unit_id) VALUES(?,CAST(? AS INTEGER))").bind(&user.id).bind(unit).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Redirect::to("/").into_response())
}

struct Later {
    when: String,
    count: i64,
}

#[derive(Template)]
#[template(path = "mistakes.html")]
struct MistakesPage<'a> {
    page: Page<'a>,
    due: i64,
    waiting: i64,
    later: Vec<Later>,
}

async fn mistakes_page(State(ctx): State<Ctx>, user: User) -> Result<Html<String>, Error> {
    let (due, later): (Vec<_>, Vec<_>) = mistakes(&ctx, &user.id).await?.into_iter().partition(|(days, _)| *days == 0);
    let page = MistakesPage {
        page: user.page(&ctx, "mistakes"),
        due: due.iter().map(|(_, count)| count).sum(),
        waiting: later.iter().map(|(_, count)| count).sum(),
        later: later.into_iter().map(|(days, count)| Later { when: capital(&in_days(days)), count }).collect(),
    };
    Ok(Html(page.render()?))
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

async fn me(State(ctx): State<Ctx>, user: User) -> Result<Json<serde_json::Value>, Error> {
    let (done, goal) = progress::week(&ctx, &user.id).await?;
    Ok(Json(serde_json::json!({
        "name": user.name,
        "theme": user.theme,
        "goal_days": user.goal_days,
        "letter_keys": user.letter_keys,
        "due": progress::due(&ctx, &user.id).await?,
        "next": progress::next(&ctx, &user.id).await?,
        "week": { "done": done, "goal": goal },
    })))
}
