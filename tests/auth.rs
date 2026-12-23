mod common;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use common::google::{fixture, forged_token, token};
use common::{TestApp, set_cookie};
use serde_json::{Value, json};
use whaleprep::auth::safe_next;

const DAY: i64 = 86_400_000;

fn location(r: &reqwest::Response) -> &str {
    r.headers()["location"].to_str().unwrap()
}

async fn google_sign_in(t: &TestApp, sub: &str, email: &str, next: &str) -> reqwest::Response {
    t.sign_in(&token(sub, email, "Asha"), next).await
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
    let r = t.sign_in(&forged_token(), "/").await;
    assert_eq!(r.status(), 401);
    assert!(set_cookie(&r, "wp").is_none());
    let page = r.text().await.unwrap();
    assert!(page.contains("Google could not confirm that account") && !page.contains("InvalidSignature"), "{page}");
    assert_eq!((t.count("sessions").await, t.count("users").await), (0, 0));
}

#[tokio::test]
async fn a_good_token_signs_in_and_goes_on() {
    let t = common::spawn_with_google().await;
    let r = google_sign_in(&t, "g1", "asha@example.com", "/papers?y=2024").await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/papers?y=2024"));
    let all = r.headers().get_all("set-cookie").iter().map(|cookie| cookie.to_str().unwrap());
    let cookie = {
        let mut all = all;
        all.find(|cookie| cookie.starts_with("wp=")).unwrap()
    };
    for part in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=7776000"] {
        assert!(cookie.split("; ").any(|p| p == part), "{part}: {cookie}");
    }
    assert!(!cookie.contains("Secure"), "a loopback site has no https: {cookie}");
    let c = t.with_cookie(&set_cookie(&r, "wp").unwrap());
    assert_eq!(c.get("/api/me").await.json::<Value>().await.unwrap()["name"], "Asha");
}

#[tokio::test]
async fn the_cookie_is_secure_on_a_public_site() {
    let token_url = common::google::stand_in().await;
    let t = common::start(
        |cfg| {
            cfg.origin = "https://prep.example".into();
            cfg.test_login = false;
        },
        |app| app.google = Some(fixture(&token_url)),
    )
    .await;
    let going = t.go_to_google("/").await;
    assert_eq!(going.part("redirect_uri"), "https://prep.example/sign-in/google/callback");
    let r = t.come_back(&going, &format!("code={}", token("g1", "asha@example.com", "Asha"))).await;
    // The __Host- prefix stops a sibling site from planting these. It needs Secure and Path=/.
    let session = set_cookie(&r, "__Host-wp").expect("a prefixed session cookie");
    assert_eq!(t.with_cookie(&session).get("/api/me").await.status(), 200);
    let unprefixed = session.strip_prefix("__Host-").unwrap();
    assert_eq!(t.with_cookie(unprefixed).get("/api/me").await.status(), 401, "a planted cookie is ignored");

    let gone = t.get("/sign-in/google").await;
    assert!(going.cookie.starts_with("__Host-wp_google_"));
    for cookie in r.headers().get_all("set-cookie").iter().chain(gone.headers().get_all("set-cookie")) {
        let cookie = cookie.to_str().unwrap();
        assert!(cookie.starts_with("__Host-") && cookie.contains("; Secure") && cookie.contains("; Path=/;"), "{cookie}");
    }
}

#[tokio::test]
async fn next_cannot_leave_the_site() {
    let t = common::spawn_with_google().await;
    for next in ["//evil.example", "https://evil.example", &format!("/{}", "x".repeat(5_000))] {
        assert_eq!(location(&google_sign_in(&t, "g1", "a@example.com", next).await), "/", "{next:.40}");
    }
    let page = t.get("/sign-in?next=//evil.example").await.text().await.unwrap();
    assert!(page.contains(r#"href="/sign-in/google?next=%2F""#), "{page}");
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
    assert_eq!(t.get("/sign-in/google").await.status(), 503);
    assert_eq!(t.get("/sign-in/google/callback?code=x&state=y").await.status(), 503);
}

#[tokio::test]
async fn signed_in_students_skip_the_sign_in_page() {
    let t = common::spawn().await;
    let r = t.login("Asha").await.get("/sign-in?next=/papers").await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/papers"));
}

#[tokio::test]
async fn the_sign_in_page_is_only_a_link() {
    let t = common::spawn_with_google().await;
    let r = t.get("/sign-in?next=/papers%3Fy=2024%26s=1").await;
    assert!(r.headers().get("set-cookie").is_none(), "nothing can expire while the page is open");
    let page = r.text().await.unwrap();
    assert!(page.contains(r#"href="/sign-in/google?next=%2Fpapers%3Fy%3D2024%26s%3D1""#), "{page}");
    assert!(!page.contains("accounts.google.com") && !page.contains(common::google::CLIENT_ID), "{page}");
    // The popup used to post here.
    assert_eq!(t.post_form("/sign-in/google", &[("credential", &token("g1", "a@b.c", "A"))]).await.status(), 404);
    assert_eq!(t.count("sessions").await, 0);
}

#[tokio::test]
async fn the_click_goes_to_google_and_back() {
    let t = common::spawn_with_google().await;
    let going = t.go_to_google("/papers?y=2024").await;
    assert_eq!(going.url.as_str().split('?').next().unwrap(), "https://accounts.google.com/o/oauth2/v2/auth");
    assert_eq!((going.part("client_id").as_str(), going.part("code_challenge_method").as_str()), (common::google::CLIENT_ID, "S256"));
    let token = token("g-pkce", "asha@example.com", "Asha");
    let r = t.come_back(&going, &format!("code={token}")).await;
    assert_eq!((r.status().as_u16(), location(&r)), (303, "/papers?y=2024"));
    let verifier = common::google::VERIFIERS.lock().unwrap()[&token].clone();
    assert_eq!(whaleprep::google::challenge(&verifier), going.part("code_challenge"));
    let name = going.cookie.split('=').next().unwrap();
    assert_eq!(set_cookie(&r, name), Some(format!("{name}=")), "the state is spent");
    let c = t.with_cookie(&set_cookie(&r, "wp").unwrap());
    assert_eq!(c.get("/api/me").await.status(), 200);
    // Reloading the last address, or clicking again, is no reason for an error.
    assert_eq!(location(&c.get(&format!("/sign-in/google/callback?code=x&state={}", going.part("state"))).await), "/");
    assert_eq!(location(&c.get("/sign-in/google?next=/you").await), "/you");
}

#[tokio::test]
async fn two_tabs_can_sign_in_at_once() {
    let t = common::spawn_with_google().await;
    let (one, two) = (t.go_to_google("/papers").await, t.go_to_google("/mistakes").await);
    let both = format!("{}; {}", one.cookie, two.cookie);
    for (tab, next) in [(&one, "/papers"), (&two, "/mistakes")] {
        let path = format!("/sign-in/google/callback?state={}&code={}", tab.part("state"), token("g1", "asha@example.com", "Asha"));
        let r = t.with_cookie(&both).get(&path).await;
        assert_eq!((r.status().as_u16(), location(&r)), (303, next));
    }
}

#[tokio::test]
async fn clicks_that_never_came_back_do_not_pile_up() {
    let t = common::spawn_with_google().await;
    let click = async |cookies: &str| t.with_cookie(cookies).get("/sign-in/google").await.headers().get_all("set-cookie").iter().filter(|cookie| cookie.to_str().unwrap().contains("Max-Age=0")).count();
    let waiting = |n: usize| (0..n).map(|i| format!("wp_google_{i}=x")).collect::<Vec<_>>().join("; ");
    assert_eq!((click(&waiting(4)).await, click(&format!("theme=dark; {}", waiting(5))).await), (0, 5));
}

#[tokio::test]
async fn coming_back_needs_the_state_from_this_browser() {
    let t = common::spawn_with_google().await;
    let (going, other) = (t.go_to_google("/").await, t.go_to_google("/").await);
    let code = format!("code={}", token("g1", "asha@example.com", "Asha"));
    let state = going.part("state");
    let twisted = format!("{}{}", &state[..8], "A".repeat(state.len() - 8));
    for (cookie, query) in [
        ("", format!("{code}&state={state}")),
        (other.cookie.as_str(), format!("{code}&state={state}")),
        (going.cookie.as_str(), format!("{code}&state={twisted}")),
        (going.cookie.as_str(), code.clone()),
        (going.cookie.as_str(), format!("{code}&state=")),
        (going.cookie.as_str(), format!("{code}&state=%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9")),
        ("wp_google_=..", format!("{code}&state=")),
    ] {
        let r = t.with_cookie(cookie).get(&format!("/sign-in/google/callback?{query}")).await;
        assert_eq!(r.status(), 400, "{cookie} {query}");
        assert!(r.text().await.unwrap().contains("This sign-in took too long, or it began in another browser."));
    }
    assert_eq!(t.count("sessions").await, 0);
}

#[tokio::test]
async fn every_way_to_fail_has_its_own_words() {
    let t = common::spawn_with_google().await;
    let cases = [
        ("error=access_denied", 200, "You did not finish signing in with Google. Nothing has changed."),
        ("error=call-0800-scam", 400, "Google could not finish signing you in."),
        ("", 400, "Google could not finish signing you in."),
        ("code=status+400+invalid_grant", 400, "This sign-in took too long, or it began in another browser."),
        ("code=status+401+invalid_client", 503, "Signing in is broken at the moment. That is our fault, not yours."),
        ("code=status+400+redirect_uri_mismatch", 503, "Signing in is broken at the moment. That is our fault, not yours."),
        ("code=status+500+x", 503, "Google cannot be reached right now."),
        ("code=status+429+x", 503, "Google cannot be reached right now."),
        ("code=not-a-token", 401, "Google could not confirm that account."),
    ];
    for (fields, status, words) in cases {
        let going = t.go_to_google("/papers").await;
        let r = t.come_back(&going, fields).await;
        assert_eq!(r.status(), status, "{fields}");
        let page = r.text().await.unwrap();
        assert!(page.contains(words), "{fields}: {page}");
        assert!(page.contains(r#"href="/sign-in/google?next=%2Fpapers""#), "{fields}: trying again still leads to the page asked for");
        assert!(!page.contains("0800") && !page.contains("own words") && !page.contains("invalid"), "{fields}: {page}");
    }
    let r = t.sign_in(&common::google::unverified_token(), "/").await;
    assert_eq!(r.status(), 401);
    assert!(r.text().await.unwrap().contains("That Google account has no confirmed email address."));
    assert_eq!((t.count("sessions").await, t.count("users").await), (0, 0));

    let unreachable = common::start(|_| {}, |app| app.google = Some(fixture("http://127.0.0.1:1"))).await;
    let r = unreachable.sign_in("x", "/").await;
    assert_eq!(r.status(), 503);
    assert!(r.text().await.unwrap().contains("Google cannot be reached right now."));
}

#[tokio::test]
async fn sign_in_needs_the_client_secret() {
    let t = common::spawn_with(|cfg| cfg.google_id = Some(common::google::CLIENT_ID.into())).await;
    assert!(t.get("/sign-in").await.text().await.unwrap().contains("Sign-in is not set up yet"));
    assert_eq!(t.get("/sign-in/google").await.status(), 503);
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
    // A form this time, on a page.
    let r = t.login("Asha").await.post_text("/account/goal", "x").await;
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
        let r = t.sign_in(&token, "/").await;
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
        (token.len(), t.sign_in(&token, "/").await.status().as_u16())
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
