use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, encode};
use rsa::RsaPrivateKey;
use rsa::pkcs1::EncodeRsaPrivateKey;
use rsa::traits::PublicKeyParts;
use serde_json::json;
use whaleprep::google::Google;

pub const CLIENT_ID: &str = "client-abc.apps.googleusercontent.com";
pub const KEY_ID: &str = "fixture-key";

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
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(KEY_ID.into());
    let claims = json!({
        "sub": sub, "email": email, "email_verified": true, "name": name,
        "exp": chrono::Utc::now().timestamp() + 3600, "aud": CLIENT_ID, "iss": "https://accounts.google.com",
    });
    encode(&header, &claims, &EncodingKey::from_rsa_der(key.to_pkcs1_der().unwrap().as_bytes())).unwrap()
}

pub fn token(sub: &str, email: &str, name: &str) -> String {
    sign(&TRUSTED, sub, email, name)
}

/// Well formed and naming a trusted key, but signed by another one.
pub fn forged_token() -> String {
    sign(&STRANGER, "1", "attacker@example.com", "Attacker")
}
