mod account;
pub(crate) mod front;
mod practice;
mod results;
mod voyage;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, ORIGIN, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use axum::routing::get;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};
use tower_http::services::ServeDir;

use crate::Ctx;
use crate::{attempts, papers};
use crate::assets::{Assets, FOREVER};
use crate::auth::{self, User};
use crate::bank::is_figure;
use crate::error::{Error, show_errors};

/// The longest request a page sends is a whole exam's answers, under 15 KB.
const MAX_BODY: usize = 64 * 1024;

/// What base.html needs. Every template has this as its `page` field; get it from
/// `Viewer::page` or `User::page`.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub theme: &'a str,
    /// The tab to mark: voyage, practice, papers, mistakes, you, or empty.
    pub active: &'a str,
    pub user: Option<&'a User>,
    pub stats_origin: Option<&'a str>,
    /// The public address, for link previews. Empty on error pages.
    pub origin: &'a str,
    pub assets: &'a Assets,
}

impl Page<'_> {
    /// The address of a static file, such as "css/base.css", with its version.
    pub fn asset(&self, name: &str) -> String {
        self.assets.address(name)
    }

    /// The addresses of everything a script imports, to load them together.
    pub fn modules(&self, name: &str) -> Vec<String> {
        self.assets.modules(name)
    }
}

pub fn app(ctx: Ctx) -> Router {
    let policies = Policies::new(ctx.google.is_some(), ctx.cfg.stats_origin.as_deref());
    Router::new()
        .route("/healthz", get(healthz))
        .merge(auth::routes(&ctx))
        .merge(attempts::routes())
        .merge(papers::routes())
        .merge(voyage::routes())
        .merge(practice::routes())
        .merge(results::routes())
        .merge(account::routes())
        .route("/static/{*name}", get(asset))
        .nest_service("/static/qimg", ServeDir::new(ctx.cfg.static_dir.join("qimg")))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .fallback(async || Error::NotFound)
        .method_not_allowed_fallback(async || Error::NotFound)
        .layer(from_fn_with_state(ctx.clone(), same_origin))
        .layer(from_fn_with_state(ctx.clone(), show_errors))
        .layer(from_fn_with_state((ctx.clone(), policies), set_headers))
        .layer(CompressionLayer::new().compress_when(DefaultPredicate::new().and(NotForContentType::const_new("font/"))))
        .with_state(ctx)
}

async fn asset(State(ctx): State<Ctx>, Path(name): Path<String>, uri: Uri, headers: HeaderMap) -> Result<Response, Error> {
    ctx.assets.reply(&name, uri.query(), &headers).ok_or(Error::NotFound)
}

async fn healthz(State(ctx): State<Ctx>) -> Result<&'static str, Error> {
    sqlx::query("SELECT 1 FROM bank.questions LIMIT 1").fetch_one(&ctx.db).await?;
    Ok("ok")
}

/// One subject and its units, for pages that list units under headings.
pub(crate) struct Subject<T> {
    pub name: String,
    pub units: Vec<T>,
}

/// Groups units that already come subject by subject.
pub(crate) fn by_subject<T>(units: impl Iterator<Item = (String, T)>) -> Vec<Subject<T>> {
    let mut subjects: Vec<Subject<T>> = Vec::new();
    for (name, unit) in units {
        match subjects.last_mut() {
            Some(subject) if subject.name == name => subject.units.push(unit),
            _ => subjects.push(Subject { name, units: vec![unit] }),
        }
    }
    subjects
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
    fn new(google: bool, stats: Option<&str>) -> Self {
        let stats = stats.map(|origin| format!(" {origin}")).unwrap_or_default();
        let build = |script: &str, connect: &str, img: &str, form: &str, rest: &str| {
            let policy = format!(
                "default-src 'self'; script-src 'self'{script}{stats}; connect-src 'self'{connect}{stats}; img-src 'self'{img}{stats}; \
                 form-action 'self'{form}; base-uri 'none'; frame-ancestors 'none'; object-src 'none'{rest}"
            );
            HeaderValue::try_from(policy).expect("origins are plain ASCII")
        };
        let other = build("", "", "", "", "");
        if !google {
            return Self { sign_in: other.clone(), other };
        }
        Self {
            // Google's documented policy is not enough: its button also adds an inline style element
            // and a data: logo, and is a page-high blank box without them.
            sign_in: build(
                " https://accounts.google.com/gsi/client",
                " https://accounts.google.com/gsi/",
                " data:",
                " https://accounts.google.com",
                "; style-src 'self' 'unsafe-inline' https://accounts.google.com/gsi/style; frame-src https://accounts.google.com/gsi/",
            ),
            other,
        }
    }
}

async fn set_headers(State((ctx, policies)): State<(Ctx, Policies)>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let policy = if path == "/sign-in" || path.starts_with("/sign-in/") { policies.sign_in } else { policies.other };
    let is_static = path.starts_with("/static/");
    let figure = path.strip_prefix("/static/qimg/").filter(|_| is_figure(path)).map(|name| (name.to_string(), request.uri().query().map(str::to_string)));
    let mut response = next.run(request).await;
    let is_found = response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED;
    let headers = response.headers_mut();
    headers.insert(CONTENT_SECURITY_POLICY, policy);
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
    if !is_static || !is_found {
        // On a shared computer, Back after signing out must not bring up the last student's pages.
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    } else if let Some((name, query)) = figure {
        let version = query.as_deref().and_then(|query| query.strip_prefix("v="));
        let is_current = version.is_some() && ctx.figures.get(&name).is_some_and(|figure| Some(figure.version.as_str()) == version);
        headers.insert(CACHE_CONTROL, if is_current { FOREVER } else { HeaderValue::from_static("public, max-age=604800") });
    }
    response
}
