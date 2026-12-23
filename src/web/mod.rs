use axum::Router;
use axum::extract::{Request, State};
use axum::http::HeaderValue;
use axum::http::header::{CONTENT_SECURITY_POLICY, ORIGIN};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::Response;
use axum::routing::get;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;

use crate::Ctx;
use crate::error::{Error, json_under_api};

const POLICY: &str = "default-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'";
const SIGN_IN_POLICY: &str = "default-src 'self'; base-uri 'none'; form-action 'self' https://accounts.google.com; frame-ancestors 'none'; object-src 'none'; \
    script-src 'self' https://accounts.google.com/gsi/client; style-src 'self' https://accounts.google.com/gsi/style; \
    connect-src 'self' https://accounts.google.com/gsi/; frame-src https://accounts.google.com/gsi/";

pub fn app(ctx: Ctx) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .nest_service("/static", ServeDir::new(&ctx.cfg.static_dir))
        .fallback(async || Error::NotFound)
        .layer(from_fn_with_state(ctx.clone(), same_origin))
        .layer(from_fn(json_under_api))
        .layer(from_fn(content_policy))
        .layer(CompressionLayer::new())
        .with_state(ctx)
}

async fn healthz(State(ctx): State<Ctx>) -> Result<&'static str, Error> {
    sqlx::query("SELECT 1 FROM bank.questions LIMIT 1").fetch_one(&ctx.db).await?;
    Ok("ok")
}

/// Refuses state changes that a page on another site could have started.
async fn same_origin(State(ctx): State<Ctx>, request: Request, next: Next) -> Result<Response, Error> {
    let from_here = request.headers().get(ORIGIN).is_some_and(|origin| origin == ctx.cfg.origin.as_str());
    if request.method().is_safe() || from_here { Ok(next.run(request).await) } else { Err(Error::Forbidden) }
}

async fn content_policy(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let policy = if path == "/sign-in" || path.starts_with("/sign-in/") { SIGN_IN_POLICY } else { POLICY };
    let mut response = next.run(request).await;
    response.headers_mut().insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(policy));
    response
}
