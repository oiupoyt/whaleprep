use askama::Template;
use axum::Json;
use axum::extract::{FromRequest, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{Method, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Redirect, Response};

use crate::Ctx;
use crate::auth::Viewer;
use crate::web::Page;

const UNREADABLE: &str = "That request could not be read. Reload the page and try again.";
pub(crate) const CLOSED: &str = "This paper is closed, so it can no longer be changed.";

/// Everything a handler can fail with. `show_errors` turns it into a page, or JSON under /api, and
/// sends `SignedOut` visitors of pages to sign in.
#[derive(Debug)]
pub enum Error {
    NotFound,
    SignedOut,
    Forbidden,
    Closed,
    /// A practice question is marked only once.
    Answered,
    BadInput(String),
    TooMany(String),
    Internal(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(e: E) -> Self {
        Self::Internal(e.into())
    }
}

/// Reads a body with `E`, such as `Json<T>`, and reports an unreadable one as `BadInput`.
pub(crate) struct Checked<E>(pub E);

impl<S: Send + Sync, E: FromRequest<S>> FromRequest<S> for Checked<E> {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Error> {
        match E::from_request(request, state).await {
            Ok(body) => Ok(Self(body)),
            Err(_) => Err(Error::BadInput(UNREADABLE.into())),
        }
    }
}

/// Travels on the response to `show_errors`, which knows the path and the settings.
#[derive(Clone)]
struct Shown {
    code: &'static str,
    title: &'static str,
    text: String,
}

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorPage<'a> {
    page: Page<'a>,
    title: &'a str,
    text: &'a str,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, title, text) = match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found", "Page not found", "Nothing at this address.".into()),
            Self::SignedOut => (StatusCode::UNAUTHORIZED, "signed_out", "Sign in first", "You are signed out. Sign in to continue.".into()),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden", "Not accepted", "That request did not come from this site. Open the page again and retry.".into()),
            Self::Closed => (StatusCode::CONFLICT, "closed", "Already closed", CLOSED.into()),
            Self::Answered => (StatusCode::CONFLICT, "answered", "Already answered", "You have already answered this question.".into()),
            Self::BadInput(text) => (StatusCode::UNPROCESSABLE_ENTITY, "bad_input", "Check what you entered", text),
            Self::TooMany(text) => (StatusCode::TOO_MANY_REQUESTS, "too_many", "Slow down", text),
            Self::Internal(e) => {
                tracing::error!("{e:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong", "Something went wrong on our side. Try again in a minute.".into())
            }
        };
        let mut response = (status, text.clone()).into_response();
        response.extensions_mut().insert(Shown { code, title, text });
        response
    }
}

impl Shown {
    fn html(&self, page: Page) -> askama::Result<String> {
        ErrorPage { page, title: self.title, text: &self.text }.render()
    }
}

pub(crate) async fn show_errors(State(ctx): State<Ctx>, request: Request, next: Next) -> Response {
    let (method, uri, headers) = (request.method().clone(), request.uri().clone(), request.headers().clone());
    let mut response = next.run(request).await;
    // Our own replies to bad input are pages or JSON. Plain text is the framework's, about an address it
    // could not read.
    let plain = response.headers().get(CONTENT_TYPE).is_some_and(|kind| kind.as_bytes().starts_with(b"text/plain"));
    if response.status() == StatusCode::BAD_REQUEST && plain {
        response = Error::BadInput(UNREADABLE.into()).into_response();
    }
    let Some(shown) = response.extensions_mut().remove::<Shown>() else {
        return response;
    };
    let status = response.status();
    if uri.path().starts_with("/api/") {
        return (status, Json(serde_json::json!({ "error": shown.text, "code": shown.code }))).into_response();
    }
    if status == StatusCode::UNAUTHORIZED {
        return Redirect::to(&sign_in_address(&method, &uri)).into_response();
    }
    // The page must still appear when the database is what failed.
    let viewer = Viewer::read(&ctx, &headers).await.unwrap_or_else(|e| {
        tracing::error!("cannot tell who is viewing the error page: {e:?}");
        Viewer::default()
    });
    let guest = uri.path() == "/guest" || uri.path().starts_with("/guest/");
    let page = if guest { viewer.guest_page(&ctx, "") } else { viewer.page(&ctx, "") };
    match shown.html(page) {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => {
            tracing::error!("cannot render the error page: {e}");
            response
        }
    }
}

/// Sends the student back to the page they asked for. A form post cannot be repeated that way.
pub(crate) fn sign_in_address(method: &Method, uri: &Uri) -> String {
    match uri.path_and_query() {
        Some(page) if method == Method::GET => {
            let query = serde_urlencoded::to_string([("next", page.as_str())]).expect("pairs of strings always encode");
            format!("/sign-in?{query}")
        }
        _ => "/sign-in".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(e: Error) -> (u16, String) {
        let r = e.into_response();
        let assets = crate::assets::Assets::default();
        let page = Page { theme: "auto", active: "", user: None, guest: false, stats_origin: None, origin: "", assets: &assets, exam: "main", track: "jee" };
        let html = r.extensions().get::<Shown>().unwrap().html(page).unwrap();
        (r.status().as_u16(), html)
    }

    #[test]
    fn each_error_has_its_status() {
        assert_eq!(shown(Error::NotFound).0, 404);
        assert_eq!(shown(Error::SignedOut).0, 401);
        assert_eq!(shown(Error::Forbidden).0, 403);
        assert_eq!(shown(Error::Closed).0, 409);
        assert_eq!(shown(Error::BadInput("Pick a chapter.".into())).0, 422);
        assert_eq!(shown(Error::TooMany("Wait.".into())).0, 429);
        assert_eq!(shown(Error::Internal(anyhow::anyhow!("x"))).0, 500);
    }

    #[test]
    fn internal_details_stay_in_the_log() {
        let (_, body) = shown(sqlx::Error::Protocol("secret table name".into()).into());
        assert!(body.contains("Something went wrong"), "{body}");
        assert!(!body.contains("secret table name"), "{body}");
    }

    #[test]
    fn messages_are_escaped() {
        let (_, body) = shown(Error::BadInput("Only <b>3</b> left".into()));
        assert!(body.contains("Only ") && !body.contains("<b>3"), "{body}");
    }

    #[test]
    fn signing_in_returns_to_the_page_asked_for() {
        let uri = Uri::from_static("/papers?y=2024&s=1");
        assert_eq!(sign_in_address(&Method::GET, &uri), "/sign-in?next=%2Fpapers%3Fy%3D2024%26s%3D1");
        assert_eq!(sign_in_address(&Method::POST, &uri), "/sign-in");
    }
}
