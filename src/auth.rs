use axum::extract::{FromRequestParts, Query, Request, State};
use axum::http::header::{COOKIE, HOST, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::{AppendHeaders, Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::bank::Track;
use crate::config::{host, is_loopback};
use crate::error::{Checked, Error};
use crate::google::{self, Fault};
use crate::web::Page;
use crate::{App, Ctx};

const SESSION: &str = "wp";
const SESSION_SECONDS: i64 = 90 * 24 * 3600;
/// Ties a sign-in to the browser that began it.
const FLOW: &str = "wp_google_";
const FLOW_SECONDS: i64 = 600;
/// Clicks that never came back are forgotten beyond this many, or their cookies would add up.
const MOST_FLOWS: usize = 5;

/// The signed-in student. As a handler argument it turns everyone else away.
#[derive(Clone, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub name: String,
    /// The theme to show: the browser's choice if it made one, otherwise the account's.
    pub theme: String,
    pub goal_days: i64,
    /// Whether the option letters and numbers pick an answer from the keyboard.
    pub letter_keys: bool,
    pub track: Track,
}

/// Whoever is looking at a page, signed in or not.
pub struct Viewer {
    pub user: Option<User>,
    pub theme: String,
}

impl Default for Viewer {
    fn default() -> Self {
        Self { user: None, theme: "auto".into() }
    }
}

impl Viewer {
    pub async fn read(app: &App, headers: &HeaderMap) -> Result<Self, Error> {
        let mut user = match own_cookie(app, headers, SESSION) {
            Some(token) => find_user(app, token).await?,
            None => None,
        };
        let theme = cookie(headers, "theme")
            .and_then(known_theme)
            .or_else(|| user.as_ref().and_then(|user| known_theme(&user.theme)))
            .unwrap_or("auto")
            .to_string();
        if let Some(user) = &mut user {
            user.theme.clone_from(&theme);
        }
        Ok(Self { user, theme })
    }

    pub fn page<'a>(&'a self, app: &'a App, active: &'a str) -> Page<'a> {
        let track = self.user.as_ref().map_or(Track::Jee, |user| user.track);
        Page { theme: &self.theme, active, user: self.user.as_ref(), guest: false, stats_origin: app.cfg.stats_origin.as_deref(), origin: &app.cfg.origin, assets: &app.assets, exam: track.default_exam().name(), track: track.name() }
    }

    /// A page for someone without an account. It is not counted.
    pub fn guest_page<'a>(&'a self, app: &'a App, active: &'a str) -> Page<'a> {
        Page { theme: &self.theme, active, user: None, guest: true, stats_origin: None, origin: &app.cfg.origin, assets: &app.assets, exam: "main", track: "jee" }
    }
}

impl User {
    pub fn page<'a>(&'a self, app: &'a App, active: &'a str) -> Page<'a> {
        Page { theme: &self.theme, active, user: Some(self), guest: false, stats_origin: app.cfg.stats_origin.as_deref(), origin: &app.cfg.origin, assets: &app.assets, exam: self.track.default_exam().name(), track: self.track.name() }
    }
}

impl FromRequestParts<Ctx> for Viewer {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, ctx: &Ctx) -> Result<Self, Error> {
        Self::read(ctx, &parts.headers).await
    }
}

impl FromRequestParts<Ctx> for User {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, ctx: &Ctx) -> Result<Self, Error> {
        let user = Viewer::read(ctx, &parts.headers).await?.user.ok_or(Error::SignedOut)?;
        if !parts.method.is_safe() && !ctx.limiter.allow(&user.id, ctx.clock.now()) {
            return Err(Error::TooMany("That was a lot in a short time. Wait a few seconds and try again.".into()));
        }
        Ok(user)
    }
}

pub(crate) fn known_theme(name: &str) -> Option<&'static str> {
    ["auto", "light", "dark"].into_iter().find(|known| *known == name)
}

/// Gives `s` if it is a path on this site, otherwise the home page.
pub fn safe_next(s: Option<&str>) -> &str {
    // Browsers drop tabs and newlines, and read a backslash as a slash.
    s.filter(|s| s.len() <= 1_000 && s.starts_with('/') && !s.starts_with("//") && s.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')).unwrap_or("/")
}

pub fn routes(app: &App) -> Router<Ctx> {
    let routes = Router::new()
        .route("/sign-in", get(sign_in))
        .route("/sign-in/google", get(go_to_google))
        .route("/sign-in/google/callback", get(back_from_google))
        .route("/sign-out", post(sign_out))
        .route("/account/delete", post(delete_account));
    if !app.cfg.test_login {
        return routes;
    }
    let test_routes = Router::new().route("/test-login", post(test_login)).route("/test-clock", post(test_clock));
    routes.merge(test_routes.route_layer(from_fn(loopback_only)))
}

/// Settings cannot tell that a tunnel leads here, but the name a visitor used can.
async fn loopback_only(request: Request, next: Next) -> Result<Response, Error> {
    let name = request.headers().get(HOST).and_then(|name| name.to_str().ok()).unwrap_or_default();
    if is_loopback(host(name)) { Ok(next.run(request).await) } else { Err(Error::NotFound) }
}

#[derive(askama::Template)]
#[template(path = "sign_in.html")]
struct SignInPage<'a> {
    page: Page<'a>,
    problem: Option<&'a str>,
    /// Where the button leads, or `None` when Google is not set up.
    google: Option<&'a str>,
}

fn sign_in_page(ctx: &App, viewer: &Viewer, next: &str, status: StatusCode, problem: Option<&str>) -> Result<Response, Error> {
    let link = format!("/sign-in/google?{}", serde_urlencoded::to_string([("next", next)])?);
    let page = SignInPage { page: viewer.page(ctx, ""), problem, google: ctx.google.is_some().then_some(link.as_str()) };
    Ok((status, Html(askama::Template::render(&page)?)).into_response())
}

fn callback_url(app: &App) -> String {
    format!("{}/sign-in/google/callback", app.cfg.origin)
}

#[derive(Deserialize)]
struct SignInQuery {
    next: Option<String>,
}

async fn sign_in(State(ctx): State<Ctx>, viewer: Viewer, Query(query): Query<SignInQuery>) -> Result<Response, Error> {
    let next = safe_next(query.next.as_deref());
    if viewer.user.is_some() {
        return Ok(Redirect::to(next).into_response());
    }
    sign_in_page(&ctx, &viewer, next, StatusCode::OK, None)
}

/// Sends the student to Google. The state and the verifier are made here, at the click, so a page left
/// open does not go stale. They wait in a cookie of their own, so two tabs do not disturb each other.
async fn go_to_google(State(ctx): State<Ctx>, viewer: Viewer, headers: HeaderMap, Query(query): Query<SignInQuery>) -> Result<Response, Error> {
    let next = safe_next(query.next.as_deref());
    if viewer.user.is_some() {
        return Ok(Redirect::to(next).into_response());
    }
    let Some(google) = &ctx.google else {
        return sign_in_page(&ctx, &viewer, next, StatusCode::SERVICE_UNAVAILABLE, None);
    };
    let (state, verifier) = (google::random_token(), google::random_token());
    let mut cookies = vec![set_cookie(&ctx, &flow_name(&state), &format!("{state}.{verifier}.{}", B64.encode(next)), FLOW_SECONDS)];
    let waiting = flows(&ctx, &headers);
    if waiting.len() >= MOST_FLOWS {
        cookies.extend(waiting.iter().map(|name| set_cookie(&ctx, name, "", 0)));
    }
    Ok((AppendHeaders(cookies), Redirect::to(&google.sign_in_url(&state, &verifier, &callback_url(&ctx)))).into_response())
}

/// Each click's cookie is named after the start of its state.
fn flow_name(state: &str) -> String {
    format!("{FLOW}{}", state.get(..8).unwrap_or_default())
}

/// The names of this browser's sign-ins that have not come back.
fn flows(app: &App, headers: &HeaderMap) -> Vec<String> {
    let names = headers.get_all(COOKIE).iter().filter_map(|line| line.to_str().ok()).flat_map(|line| line.split(';'));
    names.filter_map(|pair| pair.trim().split('=').next()?.strip_prefix(prefix(app))).filter(|name| name.starts_with(FLOW)).map(Into::into).collect()
}

#[derive(Deserialize)]
struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

const TOO_LATE: &str = "This sign-in took too long, or it began in another browser. Please try again.";

async fn back_from_google(State(ctx): State<Ctx>, viewer: Viewer, headers: HeaderMap, Query(query): Query<Callback>) -> Result<Response, Error> {
    let Some(google) = &ctx.google else {
        return sign_in_page(&ctx, &viewer, "/", StatusCode::SERVICE_UNAVAILABLE, None);
    };
    let state = query.state.unwrap_or_default();
    let name = flow_name(&state);
    let mut flow = own_cookie(&ctx, &headers, &name).unwrap_or_default().splitn(3, '.');
    if state.is_empty() || flow.next() != Some(state.as_str()) {
        // A student who is already in has reloaded this address, or gone back to it.
        return match viewer.user {
            Some(_) => Ok(Redirect::to("/").into_response()),
            None => sign_in_page(&ctx, &viewer, "/", StatusCode::BAD_REQUEST, Some(TOO_LATE)),
        };
    }
    let verifier = flow.next().unwrap_or_default();
    let next = flow.next().and_then(|next| B64.decode(next).ok()).and_then(|next| String::from_utf8(next).ok());
    let next = safe_next(next.as_deref());

    let (status, problem) = match (query.code, query.error.as_deref()) {
        (Some(code), None) => match google.exchange_code(&code, verifier, &callback_url(&ctx)).await {
            Ok(claims) => {
                let session = start_session(&ctx, &claims.sub, &claims.display_name(), Some(&claims.email)).await?;
                return Ok((AppendHeaders([session, set_cookie(&ctx, &name, "", 0)]), Redirect::to(next)).into_response());
            }
            Err(fault) => explain(&fault),
        },
        (_, Some("access_denied")) => (StatusCode::OK, "You did not finish signing in with Google. Nothing has changed."),
        (_, error) => {
            tracing::warn!("Google sent a student back without a code: {error:?}");
            (StatusCode::BAD_REQUEST, "Google could not finish signing you in. Please try again.")
        }
    };
    let page = sign_in_page(&ctx, &viewer, next, status, Some(problem))?;
    Ok((AppendHeaders([set_cookie(&ctx, &name, "", 0)]), page).into_response())
}

/// What the student is told. Google's own words go to the log only.
fn explain(fault: &Fault) -> (StatusCode, &'static str) {
    if let Fault::Misconfigured(why) = fault {
        tracing::error!("Google does not accept this site's id, secret or address: {why}");
    } else {
        tracing::warn!("a Google sign-in failed: {fault:?}");
    }
    match fault {
        Fault::Unreachable(_) => (StatusCode::SERVICE_UNAVAILABLE, "Google cannot be reached right now. Please try again in a minute."),
        Fault::Expired(_) => (StatusCode::BAD_REQUEST, TOO_LATE),
        Fault::Misconfigured(_) => (StatusCode::SERVICE_UNAVAILABLE, "Signing in is broken at the moment. That is our fault, not yours. Please try again later."),
        Fault::Unconfirmed(_) => (StatusCode::UNAUTHORIZED, "That Google account has no confirmed email address. Confirm it with Google, or use another account."),
        Fault::Refused(_) => (StatusCode::UNAUTHORIZED, "Google could not confirm that account. Please try again, or use another account."),
    }
}

async fn sign_out(State(ctx): State<Ctx>, headers: HeaderMap) -> Result<Response, Error> {
    if let Some(token) = own_cookie(&ctx, &headers, SESSION) {
        let mut tx = ctx.write().await?;
        sqlx::query("DELETE FROM sessions WHERE token_hash=?").bind(hash(token)).execute(&mut *tx).await?;
        tx.commit().await?;
    }
    Ok(leave(&ctx))
}

/// Everything about the student goes with the account. Papers they shared stay, without an owner.
async fn delete_account(State(ctx): State<Ctx>, user: User) -> Result<Response, Error> {
    let mut tx = ctx.write().await?;
    sqlx::query("DELETE FROM users WHERE id=?").bind(&user.id).execute(&mut *tx).await?;
    tx.commit().await?;
    // The log beside the database still has the old rows until it is emptied.
    if let Err(e) = sqlx::query("PRAGMA main.wal_checkpoint(TRUNCATE)").execute(&ctx.db).await {
        tracing::warn!("a deleted account stays in the write-ahead log for now: {e}");
    }
    Ok(leave(&ctx))
}

fn leave(app: &App) -> Response {
    (AppendHeaders([set_cookie(app, SESSION, "", 0)]), Redirect::to("/")).into_response()
}

#[derive(Deserialize)]
struct TestLogin {
    name: String,
}

async fn test_login(State(ctx): State<Ctx>, Checked(Json(body)): Checked<Json<TestLogin>>) -> Result<Response, Error> {
    // Google ids are digits, so a test student can never be a real one.
    let session = start_session(&ctx, &format!("test:{}", body.name), &body.name, None).await?;
    Ok((StatusCode::NO_CONTENT, AppendHeaders([session])).into_response())
}

/// Milliseconds. Setting 0 goes back to real time.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum TestClock {
    Set(i64),
    Advance(i64),
}

async fn test_clock(State(ctx): State<Ctx>, Checked(Json(body)): Checked<Json<TestClock>>) -> Json<serde_json::Value> {
    match body {
        TestClock::Set(ms) => ctx.clock.set(ms),
        TestClock::Advance(ms) => ctx.clock.advance(ms),
    }
    Json(serde_json::json!({ "now": ctx.clock.now() }))
}

/// Finds or creates the account and gives the cookie for a new session.
async fn start_session(app: &App, google_sub: &str, name: &str, email: Option<&str>) -> Result<(HeaderName, String), Error> {
    let now = app.clock.now();
    let token = google::random_token();
    let mut tx = app.write().await?;
    let user: String = sqlx::query_scalar(
        "INSERT INTO users(id,google_sub,name,email,created_at) VALUES(?,?,?,?,?)
         ON CONFLICT(google_sub) DO UPDATE SET name=excluded.name, email=excluded.email RETURNING id",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(google_sub)
    .bind(name)
    .bind(email)
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM sessions WHERE expires_at<=?").bind(now).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO sessions(token_hash,user_id,expires_at) VALUES(?,?,?)")
        .bind(hash(&token))
        .bind(user)
        .bind(now + SESSION_SECONDS * 1000)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(set_cookie(app, SESSION, &token, SESSION_SECONDS))
}

async fn find_user(app: &App, token: &str) -> Result<Option<User>, Error> {
    let user = sqlx::query_as(
        "SELECT u.id, u.name, u.theme, u.goal_days, u.letter_keys, u.track FROM sessions s JOIN users u ON u.id=s.user_id
         WHERE s.token_hash=? AND s.expires_at>?",
    )
    .bind(hash(token))
    .bind(app.clock.now())
    .fetch_optional(&app.db)
    .await?;
    Ok(user)
}

fn hash(token: &str) -> String {
    B64.encode(Sha256::digest(token))
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(name)?.strip_prefix('='))
}

fn own_cookie<'a>(app: &App, headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    cookie(headers, &format!("{}{name}", prefix(app)))
}

/// Browsers let only this exact host set a cookie with this prefix, so a sibling site cannot plant
/// one. It needs https, which a loopback site does not have.
fn prefix(app: &App) -> &'static str {
    if app.cfg.is_local() { "" } else { "__Host-" }
}

fn set_cookie(app: &App, name: &str, value: &str, seconds: i64) -> (HeaderName, String) {
    let (prefix, secure) = (prefix(app), if app.cfg.is_local() { "" } else { "; Secure" });
    (SET_COOKIE, format!("{prefix}{name}={value}; Path=/; Max-Age={seconds}; HttpOnly; SameSite=Lax{secure}"))
}
