use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, RETRY_AFTER};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tokio::sync::Semaphore;

use crate::Ctx;

const PAGE: &str = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Very busy | WhalePrep</title><h1>WhalePrep is very busy</h1><p>Nothing is lost. Please try again in a moment.</p><p><a href=\"\">Try again</a></p></html>";
const JSON: &str = r#"{"error":"WhalePrep is very busy. Try again in a moment.","code":"busy"}"#;

/// How many requests are worked on at once, and how long the rest wait for a turn. More at once would not
/// be faster on two processors: it would only make everyone wait, long after a rush is over.
pub struct Gate {
    turns: Semaphore,
    wait: Duration,
}

impl Gate {
    pub fn new(at_once: usize, wait: Duration) -> Self {
        Self { turns: Semaphore::new(at_once), wait }
    }
}

impl Default for Gate {
    fn default() -> Self {
        Self::new(64, Duration::from_secs(3))
    }
}

/// Turns requests away once the wait is too long. An exam's answers never wait here, nor does the health
/// check, which would restart the server in the middle of a rush.
pub(super) async fn gate(State(ctx): State<Ctx>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    if path == "/healthz" || path.starts_with("/static/") || path.starts_with("/api/attempts/") {
        return next.run(request).await;
    }
    let api = path.starts_with("/api/");
    match tokio::time::timeout(ctx.gate.wait, ctx.gate.turns.acquire()).await {
        Ok(_turn) => next.run(request).await,
        Err(_) => {
            let (kind, body) = if api { ("application/json", JSON) } else { ("text/html; charset=utf-8", PAGE) };
            (StatusCode::SERVICE_UNAVAILABLE, [(CONTENT_TYPE, kind), (RETRY_AFTER, "5"), (CACHE_CONTROL, "no-store")], body).into_response()
        }
    }
}
