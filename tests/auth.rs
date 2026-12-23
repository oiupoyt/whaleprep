mod common;

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use common::google::{fixture, forged_token, token};
use common::{TestApp, set_cookie};
use serde_json::{Value, json};
use whaleprep::auth::safe_next;
use whaleprep::google::Google;

const DAY: i64 = 86_400_000;

fn location(r: &reqwest::Response) -> &str {
    r.headers()["location"].to_str().unwrap()
}

async fn google_sign_in(t: &TestApp, sub: &str, email: &str, next: &str) -> reqwest::Response {
    t.post_form("/sign-in/google", &[("credential", &token(sub, email, "Asha")), ("next", next)]).await
}

#[test]
fn next_stays_on_this_site() {
    for bad in ["//evil.com", "/\\evil.com", "https://evil.com", "evil", "/a\r\nb", "/\t/evil.com", "/a\\b", "/caf\u{e9}", ""] {
        assert_eq!(safe_next(Some(bad)), "/", "{bad:?}");
    }
    assert_eq!(safe_next(None), "/");
    assert_eq!(safe_next(Some("/papers?y=2024")), "/papers?y=2024");
}

#[tokio::test]
async fn old_cookie_dies_at_sign_out() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    assert_eq!(c.get("/").await.status(), 200);
    assert_eq!(c.get("/api/me").await.json::<Value>().await.unwrap()["name"], "Asha");
    let old = c.cookie();
    let r = c.post("/sign-out").await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/"));
    assert_eq!(set_cookie(&r, "wp").as_deref(), Some("wp="));
    assert_eq!(t.with_cookie(&old).get("/api/me").await.status(), 401);
}

#[tokio::test]
async fn signing_out_leaves_other_devices_alone() {
    let t = common::spawn().await;
    let (phone, laptop) = (t.login("Asha").await, t.login("Asha").await);
    phone.post("/sign-out").await;
    assert_eq!(laptop.get("/api/me").await.status(), 200);
}

#[tokio::test]
async fn a_session_ends_after_ninety_days() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    t.clock.advance(90 * DAY - 60_000);
    assert_eq!(c.get("/api/me").await.status(), 200);
    t.clock.advance(60_001);
    assert_eq!(c.get("/api/me").await.status(), 401);
    t.login("Ravi").await;
    assert_eq!(t.count("sessions").await, 1, "the next sign-in clears old rows");
}

#[tokio::test]
async fn the_database_never_holds_the_token() {
    let t = common::spawn().await;
    let cookie = t.login("Asha").await.cookie();
    let token = cookie.strip_prefix("wp=").unwrap();
    assert_eq!(token.len(), 43, "32 bytes in base64url");
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM sessions").fetch_one(&t.ctx.db).await.unwrap();
    assert_ne!(stored, token);
    assert_eq!(t.with_cookie(&format!("wp={stored}")).get("/api/me").await.status(), 401);
}

#[tokio::test]
async fn forged_token_makes_no_session() {
    let t = common::spawn_with_google().await;
    let r = t.post_form("/sign-in/google", &[("credential", &forged_token())]).await;
    assert_eq!(r.status(), 401);
    assert!(set_cookie(&r, "wp").is_none());
    let page = r.text().await.unwrap();
    assert!(page.contains("Google could not confirm that account") && !page.contains("InvalidSignature"), "{page}");
    assert_eq!((t.count("sessions").await, t.count("users").await), (0, 0));
    assert_eq!(t.post_form("/sign-in/google", &[]).await.status(), 401);
}

#[tokio::test]
async fn a_good_token_signs_in_and_goes_on() {
    let t = common::spawn_with_google().await;
    let r = google_sign_in(&t, "g1", "asha@example.com", "/papers?y=2024").await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/papers?y=2024"));
    let cookie = r.headers()["set-cookie"].to_str().unwrap();
    for part in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=7776000"] {
        assert!(cookie.split("; ").any(|p| p == part), "{part}: {cookie}");
    }
    assert!(!cookie.contains("Secure"), "a loopback site has no https: {cookie}");
    let c = t.with_cookie(&set_cookie(&r, "wp").unwrap());
    assert_eq!(c.get("/api/me").await.json::<Value>().await.unwrap()["name"], "Asha");
}

#[tokio::test]
async fn the_cookie_is_secure_on_a_public_site() {
    let t = common::start(
        |cfg| {
            cfg.origin = "https://prep.example".into();
            cfg.test_login = false;
        },
        |app| app.google = Some(fixture("http://127.0.0.1:1")),
    )
    .await;
    let r = google_sign_in(&t, "g1", "asha@example.com", "/").await;
    // The __Host- prefix stops a sibling site from planting these. It needs Secure and Path=/.
    let session = set_cookie(&r, "__Host-wp").expect("a prefixed session cookie");
    assert_eq!(t.with_cookie(&session).get("/api/me").await.status(), 200);
    let unprefixed = session.strip_prefix("__Host-").unwrap();
    assert_eq!(t.with_cookie(unprefixed).get("/api/me").await.status(), 401, "a planted cookie is ignored");

    let page = t.get("/sign-in").await;
    assert!(set_cookie(&page, "__Host-wp_google").is_some());
    for cookie in r.headers().get_all("set-cookie").iter().chain(page.headers().get_all("set-cookie")) {
        let cookie = cookie.to_str().unwrap();
        assert!(cookie.starts_with("__Host-") && cookie.contains("; Secure") && cookie.contains("; Path=/;"), "{cookie}");
    }
}

#[tokio::test]
async fn next_cannot_leave_the_site() {
    let t = common::spawn_with_google().await;
    assert_eq!(location(&google_sign_in(&t, "g1", "a@example.com", "//evil.example").await), "/");
}

#[tokio::test]
async fn accounts_follow_the_google_id_not_the_email() {
    let t = common::spawn_with_google().await;
    google_sign_in(&t, "g1", "old@example.com", "/").await;
    google_sign_in(&t, "g1", "new@example.com", "/").await;
    assert_eq!(t.count("users").await, 1);
    let email: String = sqlx::query_scalar("SELECT email FROM users").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(email, "new@example.com");
    google_sign_in(&t, "g2", "new@example.com", "/").await;
    assert_eq!(t.count("users").await, 2);
}

#[tokio::test]
async fn email_form_is_gone() {
    let t = common::spawn().await;
    assert_eq!(t.post_form("/student", &[("name", "x"), ("email", "a@b.c")]).await.status(), 404);
}

#[tokio::test]
async fn deleting_account_removes_everything() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    c.finish_a_practice().await;
    let r = c.post("/account/delete").await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/"));
    assert_eq!(set_cookie(&r, "wp").as_deref(), Some("wp="));
    for table in ["users", "sessions", "tries", "retries", "practice", "attempts", "answers", "start_units"] {
        assert_eq!(t.count(table).await, 0, "{table}");
    }
    let owner: Option<String> = sqlx::query_scalar("SELECT owner_id FROM papers").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(owner, None, "a shared paper stays, without its owner");
}

/// The privacy page says it goes straight away, so it must not linger in unused parts of the files.
#[tokio::test]
async fn a_deleted_name_is_gone_from_the_files() {
    let t = common::spawn().await;
    let c = t.login("Zebulon Quixworth").await;
    c.finish_a_practice().await;
    let found = || {
        let folder = t.ctx.cfg.app_db.parent().unwrap();
        let files = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()).filter(|path| path.to_str().unwrap().contains("app.db"));
        files.map(|path| std::fs::read(path).unwrap().windows(9).filter(|bytes| bytes == b"Quixworth").count()).sum::<usize>()
    };
    assert!(found() > 0);
    c.post("/account/delete").await;
    assert_eq!(found(), 0);
}

#[tokio::test]
async fn deleting_needs_a_session() {
    let t = common::spawn().await;
    t.login("Asha").await;
    let r = t.post_form("/account/delete", &[]).await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/sign-in"));
    assert_eq!(t.count("users").await, 1);
}

#[tokio::test]
async fn sign_in_page_says_when_google_is_not_set_up() {
    let t = common::spawn().await;
    let r = t.get("/sign-in").await;
    assert_eq!(r.status(), 200);
    let page = r.text().await.unwrap();
    assert!(page.contains("Sign-in is not set up yet"), "{page}");
    assert!(!page.contains("accounts.google.com") && !page.contains("email"), "{page}");
    assert_eq!(t.post_form("/sign-in/google", &[("credential", "x")]).await.status(), 503);
    assert_eq!(t.get("/sign-in/google/callback?code=x&state=y").await.status(), 503);
}

#[tokio::test]
async fn signed_in_students_skip_the_sign_in_page() {
    let t = common::spawn().await;
    let r = t.login("Asha").await.get("/sign-in?next=/papers").await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/papers"));
}

fn field(link: &str, name: &str) -> String {
    link.split(&format!("{name}=")).nth(1).unwrap().split(['&', '"']).next().unwrap().to_string()
}

/// Opens the sign-in page and gives its flow cookie and the state in its Google link.
async fn begin(t: &TestApp, next: &str) -> (String, String) {
    let (cookie, page) = open_sign_in(t, next).await;
    (cookie, field(&page, "state"))
}

async fn open_sign_in(t: &TestApp, next: &str) -> (String, String) {
    let r = t.get(&format!("/sign-in?next={next}")).await;
    let cookie = set_cookie(&r, "wp_google").expect("a flow cookie");
    let page = r.text().await.unwrap();
    assert!(page.contains(common::google::CLIENT_ID), "{page}");
    (cookie, page)
}

#[tokio::test]
async fn full_page_sign_in_needs_the_state_from_this_browser() {
    let t = common::spawn_with_google().await;
    let (cookie, state) = begin(&t, "/").await;
    let path = format!("/sign-in/google/callback?code=x&state={state}");
    assert_eq!(t.get(&path).await.status(), 400, "no cookie");
    let (other, _) = begin(&t, "/").await;
    assert_eq!(t.with_cookie(&other).get(&path).await.status(), 400, "another browser");
    assert_eq!(t.with_cookie(&cookie).get("/sign-in/google/callback?code=x").await.status(), 400, "no state");
    assert_eq!(t.with_cookie("wp_google=..").get("/sign-in/google/callback?code=x&state=").await.status(), 400, "blank state");
    assert_eq!(t.count("sessions").await, 0);
}

/// The app with a stand-in for Google's token address, and what was posted there.
async fn with_token_server(status: u16) -> (TestApp, Arc<Mutex<String>>) {
    let posted = Arc::new(Mutex::new(String::new()));
    let seen = posted.clone();
    let google = axum::Router::new().route(
        "/token",
        axum::routing::post(async move |body: String| {
            *seen.lock().unwrap() = body;
            let reply = json!({ "id_token": token("g1", "asha@example.com", "Asha") });
            (axum::http::StatusCode::from_u16(status).unwrap(), axum::Json(reply))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let token_url = format!("http://{}/token", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, google).await.unwrap() });
    (common::start(|_| {}, |app| app.google = Some(fixture(&token_url))).await, posted)
}

#[tokio::test]
async fn full_page_sign_in_works() {
    let (t, posted) = with_token_server(200).await;
    let (cookie, page) = open_sign_in(&t, "/papers%3Fy=2024").await;
    let state = field(&page, "state");
    let r = t.with_cookie(&cookie).get(&format!("/sign-in/google/callback?code=good&state={state}")).await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/papers?y=2024"));
    assert_eq!(set_cookie(&r, "wp_google").as_deref(), Some("wp_google="), "the state is spent");
    let sent = posted.lock().unwrap().clone();
    assert!(sent.contains("code=good") && sent.contains("sign-in%2Fgoogle%2Fcallback"), "{sent}");
    assert_eq!(whaleprep::google::challenge(&field(&sent, "code_verifier")), field(&page, "code_challenge"));
    let c = t.with_cookie(&set_cookie(&r, "wp").unwrap());
    assert_eq!(c.get("/api/me").await.status(), 200);
}

#[tokio::test]
async fn googles_error_text_is_not_shown() {
    let t = common::spawn_with_google().await;
    let (cookie, state) = begin(&t, "/").await;
    let r = t.with_cookie(&cookie).get(&format!("/sign-in/google/callback?error=call-0800-scam&state={state}")).await;
    assert_eq!(r.status(), 400);
    assert!(!r.text().await.unwrap().contains("0800"));
}

#[tokio::test]
async fn google_being_down_is_said_plainly() {
    let (failing, _) = with_token_server(500).await;
    for t in [common::spawn_with_google().await, failing] {
        let (cookie, state) = begin(&t, "/").await;
        let r = t.with_cookie(&cookie).get(&format!("/sign-in/google/callback?code=x&state={state}")).await;
        assert_eq!(r.status(), 503);
        assert!(r.text().await.unwrap().contains("Google cannot be reached"));
    }
}

#[tokio::test]
async fn the_full_page_link_needs_a_client_secret() {
    let t = common::start(|_| {}, |app| app.google = Some(Google::new(common::google::CLIENT_ID, ""))).await;
    let r = t.get("/sign-in").await;
    assert!(set_cookie(&r, "wp_google").is_none());
    let page = r.text().await.unwrap();
    assert!(page.contains("google-button") && !page.contains("oauth2"), "{page}");
}

#[tokio::test]
async fn test_routes_exist_only_with_test_login() {
    let t = common::spawn_with(|cfg| cfg.test_login = false).await;
    assert_eq!(t.post_json("/test-login", json!({ "name": "Asha" })).await.status(), 404);
    assert_eq!(t.post_json("/test-clock", json!({ "advance": 1 })).await.status(), 404);
    assert_eq!(t.count("sessions").await, 0);
}

/// A tunnel to a test server passes the public name on, and anyone can type an Origin header.
#[tokio::test]
async fn test_routes_answer_only_to_a_loopback_host() {
    let t = common::spawn().await;
    let post = async |path: &str, host: &str, body: Value| {
        t.http.post(t.url(path)).header("origin", &t.ctx.cfg.origin).header("host", host).json(&body).send().await.unwrap()
    };
    for host in ["whaleprep.oiupoyt.space", "127.0.0.1.evil.example", "localhost.evil.example:8080", "evil.example:80"] {
        let r = post("/test-login", host, json!({ "name": "Asha" })).await;
        assert_eq!(r.status(), 404, "{host}");
        assert!(r.text().await.unwrap().contains("Nothing at this address"));
        assert_eq!(post("/test-clock", host, json!({ "set": 1 })).await.status(), 404, "{host}");
    }
    assert_eq!(t.count("sessions").await, 0);
    assert_ne!(t.clock.now(), 1);
    for host in ["localhost:8080", "127.0.0.1", "[::1]:8080"] {
        assert_eq!(post("/test-login", host, json!({ "name": "Asha" })).await.status(), 204, "{host}");
    }
}

#[tokio::test]
async fn unreadable_requests_get_our_own_errors() {
    let t = common::spawn_with_google().await;
    let send = async |path: &str, kind: &str, body: &'static str| {
        t.http.post(t.url(path)).header("origin", &t.ctx.cfg.origin).header("content-type", kind).body(body).send().await.unwrap()
    };
    for (kind, body) in [("application/json", "{"), ("application/json", "{\"name\":1}"), ("text/plain", "{}")] {
        let r = send("/test-login", kind, body).await;
        assert_eq!(r.status(), 422, "{kind} {body}");
        assert!(r.text().await.unwrap().contains("could not be read"));
    }
    let r = send("/sign-in/google", "text/plain", "x").await;
    assert_eq!(r.status(), 422);
    assert!(r.text().await.unwrap().contains("<h1>"));
}

/// JSON hidden in text inside JSON, which serde_json before 1.0.157 unpacked without counting the depth
/// (RUSTSEC-2026-0650). One request without an account could stop the server.
fn nested(layers: usize, width: usize) -> String {
    let mut nested = "1".to_string();
    for _ in 0..layers {
        let text = format!("{}{nested}{}", "[".repeat(width), "]".repeat(width)).replace('\\', "\\u005c").replace('"', "\\u0022");
        nested = format!(r#"{{"$serde_json::private::RawValue":"{text}"}}"#);
    }
    nested
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_nested_token_header_does_not_stop_the_server() {
    let t = common::spawn_with_google().await;
    for layers in 1.. {
        let header = format!(r#"{{"alg":"RS256","typ":"JWT","kid":"{}","x":{}}}"#, common::google::KEY_ID, nested(layers, 110));
        let token = format!("{}.e30.AAAA", B64.encode(header));
        if token.len() > 8192 {
            assert!(layers > 5, "only {layers} layers fit");
            break;
        }
        let r = t.post_form("/sign-in/google", &[("credential", &token)]).await;
        assert_eq!(r.status(), 401, "{layers} layers, {} characters", token.len());
    }
    assert_eq!(t.get("/healthz").await.status(), 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deeply_nested_json_does_not_stop_the_server() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    let open = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    for (path, field) in [("/api/theme", "theme"), ("/api/keys", "on"), ("/api/papers/count", "units"), ("/api/attempts/x/answers", "items"), ("/api/practice/x/answer", "qid")] {
        for deep in [open(120), open(20_000), "[".repeat(30_000), nested(6, 110)] {
            let r = c.post_text(path, &format!(r#"{{"{field}":{deep}}}"#)).await;
            assert_eq!(r.status(), 422, "{path}");
        }
        // A field nobody reads is skipped, however deep.
        let r = c.post_text(path, &format!(r#"{{"other":{}}}"#, open(20_000))).await;
        assert!(r.status().as_u16() < 500, "{path}");
    }
    assert_eq!(t.get("/healthz").await.status(), 200);
}

#[tokio::test]
async fn requests_have_a_size_limit() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    let padded = |size: usize| format!(r#"{{"theme":"dark"{}}}"#, " ".repeat(size));
    assert_eq!(c.post_text("/api/theme", &padded(60_000)).await.status(), 200);
    assert_eq!(c.post_text("/api/theme", &padded(70_000)).await.status(), 422);
    assert_eq!(c.post_fields("/account/goal", &format!("days=3&x={}", "x".repeat(70_000))).await.status(), 422);

    // The longest save there is, 90 questions each with the longest answer, is far below that.
    let item = json!({ "qid": 14_000, "seq": 1_766_476_800_000_i64, "value": "-1234567890.123456789", "marked": false, "ms": 10_800_000 });
    assert!(90 * (item.to_string().len() + 1) < 15_000);
}

#[tokio::test]
async fn google_tokens_have_a_size_limit() {
    let t = common::spawn_with_google().await;
    let sign_in = async |name: usize| {
        let token = token("g1", "asha@example.com", &"a".repeat(name));
        (token.len(), t.post_form("/sign-in/google", &[("credential", &token)]).await.status().as_u16())
    };
    // Google's are normally under 2,000 characters.
    let (size, status) = sign_in(2_000).await;
    assert!(size > 3_000 && status == 303, "{size} {status}");
    let (size, status) = sign_in(3_000).await;
    assert!((4_097..6_000).contains(&size) && status == 401, "{size} {status}");
}

/// The tests above also depend on limits around the parser. This one is about the parser alone, on a
/// stack as small as the server's.
#[test]
fn the_json_parser_counts_depth_everywhere() {
    let parse = || (serde_json::from_str::<Value>(&nested(12, 110)).is_err(), serde_json::from_str::<Value>(&"[".repeat(100_000)).is_err());
    let small = std::thread::Builder::new().stack_size(2 << 20).spawn(parse).unwrap();
    assert_eq!(small.join().unwrap(), (true, true));
}

#[tokio::test]
async fn test_clock_sets_and_advances() {
    let t = common::spawn().await;
    let now = async |body| t.post_json("/test-clock", body).await.json::<Value>().await.unwrap()["now"].as_i64();
    assert_eq!(now(json!({ "set": 5_000 })).await, Some(5_000));
    assert_eq!(now(json!({ "advance": 250 })).await, Some(5_250));
    assert_eq!(t.clock.now(), 5_250);
    assert_eq!(t.post_json("/test-clock", json!({ "rewind": 1 })).await.status(), 422);
}

#[tokio::test]
async fn the_missing_page_still_knows_the_student() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    assert!(c.get("/nope").await.text().await.unwrap().contains("Asha"));
    assert!(!t.get("/nope").await.text().await.unwrap().contains("Asha"));
}

#[tokio::test]
async fn theme_comes_from_the_cookie_then_the_account() {
    let t = common::spawn().await;
    let shown = async |cookie: &str, path: &str| {
        let page = t.with_cookie(cookie).get(path).await.text().await.unwrap();
        page.split("data-theme=\"").nth(1).unwrap().split('"').next().unwrap().to_string()
    };
    let asha = t.login("Asha").await.cookie();
    sqlx::query("UPDATE users SET theme='dark'").execute(&t.ctx.db).await.unwrap();
    for path in ["/", "/nope"] {
        assert_eq!(shown("", path).await, "auto");
        assert_eq!(shown("theme=light", path).await, "light");
        assert_eq!(shown("theme=\"><script>", path).await, "auto");
        assert_eq!(shown(&asha, path).await, "dark");
        assert_eq!(shown(&format!("theme=light; {asha}"), path).await, "light");
        assert_eq!(shown(&format!("theme=pink; {asha}"), path).await, "dark");
    }
}
