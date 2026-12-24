use askama::Template;
use axum::extract::{Form, State};
use axum::response::{Html, Redirect};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::Ctx;
use crate::auth::{User, Viewer, known_theme};
use crate::bank::Track;
use crate::error::{Checked, Error};
use crate::web::Page;

pub(super) fn routes() -> Router<Ctx> {
    Router::new()
        .route("/you", get(you))
        .route("/account/goal", post(set_goal))
        .route("/account/track", post(set_track))
        .route("/api/theme", post(set_theme))
        .route("/api/keys", post(set_keys))
        .route("/privacy", get(privacy))
        .route("/terms", get(terms))
}

#[derive(Template)]
#[template(path = "you.html")]
struct YouPage<'a> {
    page: Page<'a>,
    name: &'a str,
    email: Option<String>,
    goal: i64,
}

async fn you(State(ctx): State<Ctx>, user: User) -> Result<Html<String>, Error> {
    let email = sqlx::query_scalar("SELECT email FROM users WHERE id=?").bind(&user.id).fetch_one(&ctx.db).await?;
    Ok(Html(YouPage { page: user.page(&ctx, "you"), name: &user.name, email, goal: user.goal_days }.render()?))
}

#[derive(Deserialize)]
struct Goal {
    days: i64,
}

async fn set_goal(State(ctx): State<Ctx>, user: User, Checked(Form(goal)): Checked<Form<Goal>>) -> Result<Redirect, Error> {
    if !(1..=7).contains(&goal.days) {
        return Err(Error::BadInput("Choose between 1 and 7 days a week.".into()));
    }
    let mut tx = ctx.write().await?;
    sqlx::query("UPDATE users SET goal_days=? WHERE id=?").bind(goal.days).bind(&user.id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Redirect::to("/you"))
}

#[derive(Deserialize)]
struct TrackChoice {
    track: String,
}

async fn set_track(State(ctx): State<Ctx>, user: User, Checked(Form(choice)): Checked<Form<TrackChoice>>) -> Result<Redirect, Error> {
    let track = match choice.track.as_str() {
        "jee" => Track::Jee,
        "neet" => Track::Neet,
        _ => return Err(Error::BadInput("Choose JEE or NEET.".into())),
    };
    let mut tx = ctx.write().await?;
    sqlx::query("UPDATE users SET track=? WHERE id=?").bind(track.name()).bind(&user.id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Redirect::to("/you"))
}

#[derive(Deserialize)]
struct Theme {
    theme: String,
}

async fn set_theme(State(ctx): State<Ctx>, user: User, Checked(Json(body)): Checked<Json<Theme>>) -> Result<Json<serde_json::Value>, Error> {
    let theme = known_theme(&body.theme).ok_or_else(|| Error::BadInput("Choose auto, light or dark.".into()))?;
    let mut tx = ctx.write().await?;
    sqlx::query("UPDATE users SET theme=? WHERE id=?").bind(theme).bind(&user.id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({})))
}

#[derive(Deserialize)]
struct Keys {
    on: bool,
}

async fn set_keys(State(ctx): State<Ctx>, user: User, Checked(Json(body)): Checked<Json<Keys>>) -> Result<Json<serde_json::Value>, Error> {
    let mut tx = ctx.write().await?;
    sqlx::query("UPDATE users SET letter_keys=? WHERE id=?").bind(body.on).bind(&user.id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({})))
}

#[derive(Template)]
#[template(path = "privacy.html")]
struct PrivacyPage<'a> {
    page: Page<'a>,
}

async fn privacy(State(ctx): State<Ctx>, viewer: Viewer) -> Result<Html<String>, Error> {
    Ok(Html(PrivacyPage { page: viewer.page(&ctx, "") }.render()?))
}

#[derive(Template)]
#[template(path = "terms.html")]
struct TermsPage<'a> {
    page: Page<'a>,
}

async fn terms(State(ctx): State<Ctx>, viewer: Viewer) -> Result<Html<String>, Error> {
    Ok(Html(TermsPage { page: viewer.page(&ctx, "") }.render()?))
}
