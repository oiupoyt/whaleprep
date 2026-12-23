use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use axum::http::StatusCode;
use axum::routing::post;
use axum::{Form, Json};
use reqwest::Response;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, encode};
use rsa::RsaPrivateKey;
use rsa::pkcs1::EncodeRsaPrivateKey;
use rsa::traits::PublicKeyParts;
use serde_json::{Value, json};
use whaleprep::google::Google;

use super::TestApp;

pub const CLIENT_ID: &str = "client-abc.apps.googleusercontent.com";
pub const KEY_ID: &str = "fixture-key";

/// The PKCE verifier that came with each code.
pub static VERIFIERS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
static TRUSTED: LazyLock<RsaPrivateKey> = LazyLock::new(new_key);
static STRANGER: LazyLock<RsaPrivateKey> = LazyLock::new(new_key);

fn new_key() -> RsaPrivateKey {
    RsaPrivateKey::new(&mut rand::thread_rng(), 2048).unwrap()
}

pub fn fixture(token_url: &str) -> Google {
    let part = |n: &rsa::BigUint| B64.encode(n.to_bytes_be());
    let key = DecodingKey::from_rsa_components(&part(TRUSTED.n()), &part(TRUSTED.e())).unwrap();
    Google::with_keys(CLIENT_ID, vec![(KEY_ID.into(), key)], token_url)
}

fn sign(key: &RsaPrivateKey, sub: &str, email: &str, name: &str) -> String {
    sign_with(key, sub, email, name, true)
}

fn sign_with(key: &RsaPrivateKey, sub: &str, email: &str, name: &str, verified: bool) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(KEY_ID.into());
    let claims = json!({
        "sub": sub, "email": email, "email_verified": verified, "name": name,
        "exp": chrono::Utc::now().timestamp() + 3600, "aud": CLIENT_ID, "iss": "https://accounts.google.com",
    });
    encode(&header, &claims, &EncodingKey::from_rsa_der(key.to_pkcs1_der().unwrap().as_bytes())).unwrap()
}

pub fn token(sub: &str, email: &str, name: &str) -> String {
    sign(&TRUSTED, sub, email, name)
}

pub fn unverified_token() -> String {
    sign_with(&TRUSTED, "g9", "asha@example.com", "Asha", false)
}

/// Well formed and naming a trusted key, but signed by another one.
pub fn forged_token() -> String {
    sign(&STRANGER, "1", "attacker@example.com", "Attacker")
}

/// Answers as Google's token address does. The code says what to answer: a token to hand over, or
/// "status STATUS ERROR" for a failure.
pub async fn stand_in() -> String {
    async fn reply(Form(asked): Form<HashMap<String, String>>) -> (StatusCode, Json<Value>) {
        let has = |name: &str| asked.get(name).is_some_and(|value| !value.is_empty());
        assert!(has("client_id") && has("client_secret") && asked["redirect_uri"].ends_with("/sign-in/google/callback"), "{asked:?}");
        if let Some((status, error)) = asked["code"].strip_prefix("status ").and_then(|rest| rest.split_once(' ')) {
            return (status.parse().unwrap(), Json(json!({ "error": error, "error_description": "Google's own words" })));
        }
        VERIFIERS.lock().unwrap().insert(asked["code"].clone(), asked["code_verifier"].clone());
        (StatusCode::OK, Json(json!({ "id_token": asked["code"] })))
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/token", listener.local_addr().unwrap());
    let google = axum::Router::new().route("/token", post(reply));
    tokio::spawn(async move { axum::serve(listener, google).await.unwrap() });
    url
}

/// A sign-in between the click and coming back from Google.
pub struct Going {
    pub cookie: String,
    /// The address on Google's site.
    pub url: reqwest::Url,
}

impl Going {
    pub fn part(&self, name: &str) -> String {
        self.url.query_pairs().find(|(key, _)| key == name).unwrap_or_else(|| panic!("no {name}: {}", self.url)).1.into_owned()
    }
}

impl TestApp {
    /// Clicks the link on the sign-in page.
    pub async fn go_to_google(&self, next: &str) -> Going {
        let r = self.get(&format!("/sign-in/google?next={}", encoded(next))).await;
        assert_eq!(r.status(), 303);
        let cookie = r.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
        Going { cookie, url: r.headers()["location"].to_str().unwrap().parse().unwrap() }
    }

    /// Comes back from Google with these query fields besides the state.
    pub async fn come_back(&self, going: &Going, fields: &str) -> Response {
        self.with_cookie(&going.cookie).get(&format!("/sign-in/google/callback?state={}&{fields}", going.part("state"))).await
    }

    /// Signs in the whole way, with Google giving this token.
    pub async fn sign_in(&self, token: &str, next: &str) -> Response {
        let going = self.go_to_google(next).await;
        self.come_back(&going, &format!("code={}", encoded(token))).await
    }
}

fn encoded(text: &str) -> String {
    reqwest::Url::parse_with_params("http://x", [("x", text)]).unwrap().query().unwrap()[2..].to_string()
}
