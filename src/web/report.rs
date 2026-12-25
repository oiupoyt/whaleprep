use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::routing::post;
use serde::Deserialize;

use crate::Ctx;
use crate::error::{Checked, Error};

/// Nobody has to sign in to report, so this is what keeps the table small.
const REPORTS_A_DAY: i64 = 500;

#[derive(Deserialize)]
struct Report {
    qid: i64,
    reason: String,
}

pub(super) fn routes() -> Router<Ctx> {
    Router::new().route("/api/report", post(report))
}

/// Notes that something is wrong with a question. It does not say who told us.
async fn report(State(ctx): State<Ctx>, Checked(Json(body)): Checked<Json<Report>>) -> Result<Json<serde_json::Value>, Error> {
    if !["answer", "solution", "text"].contains(&body.reason.as_str()) {
        return Err(Error::BadInput("Pick what is wrong.".into()));
    }
    let known: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM bank.questions WHERE id=?)").bind(body.qid).fetch_one(&ctx.db).await?;
    if !known {
        return Err(Error::NotFound);
    }
    let now = ctx.clock.now();
    let mut tx = ctx.write().await?;
    let today: i64 = sqlx::query_scalar("SELECT count(*) FROM reports WHERE at>?").bind(now - 24 * 3_600_000).fetch_one(&mut *tx).await?;
    if today >= REPORTS_A_DAY {
        return Err(Error::TooMany("Too many reports today. Try again tomorrow.".into()));
    }
    sqlx::query("INSERT INTO reports(qid,reason,at) VALUES(?,?,?)").bind(body.qid).bind(&body.reason).bind(now).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({})))
}
