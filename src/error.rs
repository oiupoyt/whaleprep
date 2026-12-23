use askama::Template;
use axum::Json;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};

/// Everything a handler can fail with. Answers with a page, or with JSON under /api.
#[derive(Debug)]
pub enum Error {
    NotFound,
    SignedOut,
    Forbidden,
    Closed,
    BadInput(String),
    Internal(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(e: E) -> Self {
        Self::Internal(e.into())
    }
}

/// Kept on the response so `json_under_api` can answer in the other format.
#[derive(Clone)]
struct Shown {
    code: &'static str,
    text: String,
}

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorPage<'a> {
    title: &'a str,
    text: &'a str,
    sign_in: bool,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let sign_in = matches!(self, Self::SignedOut);
        let (status, code, title, text) = match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found", "Page not found", "Nothing at this address.".into()),
            Self::SignedOut => (StatusCode::UNAUTHORIZED, "signed_out", "Sign in first", "You are signed out. Sign in to continue.".into()),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden", "Not accepted", "That request did not come from this site. Open the page again and retry.".into()),
            Self::Closed => (StatusCode::CONFLICT, "closed", "Already closed", "This is closed, so it can no longer be changed.".into()),
            Self::BadInput(text) => (StatusCode::UNPROCESSABLE_ENTITY, "bad_input", "Check what you entered", text),
            Self::Internal(e) => {
                tracing::error!("{e:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong", "Something went wrong on our side. Try again in a minute.".into())
            }
        };
        let page = ErrorPage { title, text: &text, sign_in }.render();
        let mut response = match page {
            Ok(html) => (status, Html(html)).into_response(),
            Err(e) => {
                tracing::error!("cannot render the error page: {e}");
                (status, text.clone()).into_response()
            }
        };
        response.extensions_mut().insert(Shown { code, text });
        response
    }
}

pub(crate) async fn json_under_api(request: Request, next: Next) -> Response {
    let is_api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    match response.extensions_mut().remove::<Shown>() {
        Some(Shown { code, text }) if is_api => {
            (response.status(), Json(serde_json::json!({ "error": text, "code": code }))).into_response()
        }
        _ => response,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn shown(e: Error) -> (u16, String) {
        let r = e.into_response();
        let status = r.status().as_u16();
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn each_error_has_its_status() {
        assert_eq!(shown(Error::NotFound).await.0, 404);
        assert_eq!(shown(Error::SignedOut).await.0, 401);
        assert_eq!(shown(Error::Forbidden).await.0, 403);
        assert_eq!(shown(Error::Closed).await.0, 409);
        assert_eq!(shown(Error::BadInput("Pick a chapter.".into())).await.0, 422);
        assert_eq!(shown(Error::Internal(anyhow::anyhow!("x"))).await.0, 500);
    }

    #[tokio::test]
    async fn internal_details_stay_in_the_log() {
        let (_, body) = shown(sqlx::Error::Protocol("secret table name".into()).into()).await;
        assert!(body.contains("Something went wrong"), "{body}");
        assert!(!body.contains("secret table name"), "{body}");
    }

    #[tokio::test]
    async fn messages_are_escaped() {
        let (_, body) = shown(Error::BadInput("Only <b>3</b> left".into())).await;
        assert!(body.contains("Only ") && !body.contains("<b>3"), "{body}");
    }

    #[tokio::test]
    async fn signed_out_page_offers_sign_in() {
        assert!(shown(Error::SignedOut).await.1.contains(r#"href="/sign-in""#));
    }
}
