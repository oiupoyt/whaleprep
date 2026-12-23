use axum::Router;
use axum::extract::{Request, State};
use axum::http::HeaderValue;
use axum::http::header::{CONTENT_SECURITY_POLICY, ORIGIN};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use axum::routing::get;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;

use crate::Ctx;
use crate::error::{Error, show_errors};

/// What base.html needs. Every template has this as its `page` field; get it from `App::page`.
#[derive(Clone, Copy, Default)]
pub struct Page<'a> {
    pub stats_origin: Option<&'a str>,
}

pub fn app(ctx: Ctx) -> Router {
    let policies = Policies::new(ctx.cfg.stats_origin.as_deref());
    Router::new()
        .route("/healthz", get(healthz))
        .nest_service("/static", ServeDir::new(&ctx.cfg.static_dir))
        .fallback(async || Error::NotFound)
        .layer(from_fn_with_state(ctx.clone(), same_origin))
        .layer(from_fn_with_state(ctx.clone(), show_errors))
        .layer(from_fn_with_state(policies, content_policy))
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

#[derive(Clone)]
struct Policies {
    sign_in: HeaderValue,
    other: HeaderValue,
}

impl Policies {
    fn new(stats: Option<&str>) -> Self {
        let stats = stats.map(|origin| format!(" {origin}")).unwrap_or_default();
        let build = |script: &str, connect: &str, form: &str, rest: &str| {
            let policy = format!(
                "default-src 'self'; script-src 'self'{script}{stats}; connect-src 'self'{connect}{stats}; img-src 'self'{stats}; \
                 form-action 'self'{form}; base-uri 'none'; frame-ancestors 'none'; object-src 'none'{rest}"
            );
            HeaderValue::try_from(policy).expect("origins are plain ASCII")
        };
        Self {
            sign_in: build(
                " https://accounts.google.com/gsi/client",
                " https://accounts.google.com/gsi/",
                " https://accounts.google.com",
                "; style-src 'self' https://accounts.google.com/gsi/style; frame-src https://accounts.google.com/gsi/",
            ),
            other: build("", "", "", ""),
        }
    }
}

async fn content_policy(State(policies): State<Policies>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let policy = if path == "/sign-in" || path.starts_with("/sign-in/") { policies.sign_in } else { policies.other };
    let mut response = next.run(request).await;
    response.headers_mut().insert(CONTENT_SECURITY_POLICY, policy);
    response
}
