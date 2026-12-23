mod common;

use whaleprep::App;
use whaleprep::bank::{Kind, questions};
use whaleprep::config::Config;
use whaleprep::error::Error;
use whaleprep::time::Clock;

fn csp(r: &reqwest::Response) -> String {
    r.headers()["content-security-policy"].to_str().unwrap().to_string()
}

#[tokio::test]
async fn health_and_missing_page() {
    let t = common::spawn().await;
    assert_eq!(t.get("/healthz").await.status(), 200);
    let r = t.get("/nope").await;
    assert_eq!(r.status(), 404);
    assert!(r.headers()["content-type"].to_str().unwrap().starts_with("text/html"));
    assert!(r.text().await.unwrap().contains("Nothing at this address"));
}

#[tokio::test]
async fn a_wrong_method_is_answered_like_a_missing_page() {
    let t = common::spawn().await;
    let r = t.get("/sign-out").await;
    assert_eq!(r.status(), 404);
    assert!(r.text().await.unwrap().contains("Nothing at this address"));
    let r = t.post_form("/api/me", &[]).await;
    assert_eq!(r.json::<serde_json::Value>().await.unwrap()["code"], "not_found");
}

#[tokio::test]
async fn the_error_page_appears_without_the_database() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    t.ctx.db.close().await;
    let r = c.get("/healthz").await;
    assert_eq!(r.status(), 500);
    let page = r.text().await.unwrap();
    assert!(page.contains("Something went wrong on our side") && page.contains(r#"data-theme="auto""#), "{page}");
}

#[tokio::test]
async fn missing_api_address_answers_in_json() {
    let t = common::spawn().await;
    let r = t.get("/api/nope").await;
    assert_eq!(r.status(), 404);
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["code"], "not_found");
    assert!(body["error"].as_str().unwrap().contains("Nothing at this address"));
}

#[tokio::test]
async fn post_from_another_site_is_refused() {
    let t = common::spawn().await;
    let r = t.http.post(t.url("/sign-out")).header("origin", "https://evil.example").send().await.unwrap();
    assert_eq!(r.status(), 403);
}

#[tokio::test]
async fn post_without_an_origin_is_refused() {
    let t = common::spawn().await;
    let r = t.http.post(t.url("/api/nope")).send().await.unwrap();
    assert_eq!(r.status(), 403);
    assert_eq!(r.json::<serde_json::Value>().await.unwrap()["code"], "forbidden");
}

#[tokio::test]
async fn post_from_this_site_reaches_the_router() {
    let t = common::spawn().await;
    assert_eq!(t.post_form("/nope", &[]).await.status(), 404);
}

#[tokio::test]
async fn only_sign_in_pages_may_load_google() {
    let t = common::spawn_with_google().await;
    for path in ["/", "/healthz", "/nope", "/static/favicon.png", "/api/nope", "/sign-in-later"] {
        let policy = csp(&t.get(path).await);
        assert!(policy.contains("default-src 'self'"), "{path}: {policy}");
        assert!(!policy.contains("google") && !policy.contains("unsafe") && !policy.contains("data:"), "{path}: {policy}");
    }
    for path in ["/sign-in", "/sign-in/google/callback"] {
        let policy = csp(&t.get(path).await);
        assert_eq!(sources(&policy, "script-src"), " 'self' https://accounts.google.com/gsi/client", "{path}");
        // Google's button puts a style element and a data: logo into the page.
        assert!(sources(&policy, "style-src").contains("'unsafe-inline'") && sources(&policy, "img-src").contains("data:"), "{path}: {policy}");
    }
}

#[tokio::test]
async fn sign_in_page_stays_strict_without_google() {
    let t = common::spawn().await;
    assert_eq!(csp(&t.get("/sign-in").await), csp(&t.get("/").await));
}

/// On a shared computer, Back after signing out must not bring up the last student's pages.
#[tokio::test]
async fn only_static_files_may_be_kept_by_the_browser() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    for path in ["/", "/you", "/papers", "/papers/new", "/practice", "/mistakes", "/privacy", "/sign-in", "/nope", "/api/me", "/healthz"] {
        assert_eq!(c.get(path).await.headers()["cache-control"], "no-store", "{path}");
    }
    assert_eq!(c.post("/sign-out").await.headers()["cache-control"], "no-store");
    assert!(t.get("/static/favicon.png").await.headers().get("cache-control").is_none());
}

#[tokio::test]
async fn every_reply_has_the_safety_headers() {
    let t = common::spawn().await;
    for path in ["/", "/nope", "/api/me", "/static/favicon.png"] {
        let r = t.get(path).await;
        assert_eq!((&r.headers()["x-content-type-options"], &r.headers()["referrer-policy"]), (&"nosniff".parse().unwrap(), &"strict-origin-when-cross-origin".parse().unwrap()), "{path}");
    }
}

#[tokio::test]
async fn an_address_that_cannot_be_read_gets_our_own_page() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    for path in ["/s/%ff", "/sign-in?next=a&next=b", "/result/%ff"] {
        let r = c.get(path).await;
        assert!(r.status().is_client_error(), "{path}");
        let page = r.text().await.unwrap();
        assert!(page.contains("<h1>") && !page.contains("deserialize") && !page.contains("UTF-8"), "{path}: {page}");
    }
    let r = c.post_json("/api/attempts/%ff/answers", serde_json::json!({ "items": [] })).await;
    assert_eq!(r.json::<serde_json::Value>().await.unwrap()["code"], "bad_input");
}

fn sources<'a>(policy: &'a str, directive: &str) -> &'a str {
    policy.split("; ").find_map(|d| d.strip_prefix(directive)).unwrap_or_default()
}

#[tokio::test]
async fn nothing_external_is_allowed_by_default() {
    let t = common::spawn().await;
    let r = t.get("/nope").await;
    assert!(!csp(&r).contains("http"), "{}", csp(&r));
    // Link previews name our own address in full. Nothing else may.
    let page = r.text().await.unwrap().replace(&format!("=\"{}/", t.ctx.cfg.origin), "=\"/");
    assert!(!page.contains("=\"http") && !page.contains("=\"//"), "{page}");
}

#[tokio::test]
async fn stats_site_is_allowed_and_loaded_when_set() {
    let stats = |cfg: &mut Config| cfg.stats_origin = Some("https://stats.example".into());
    let t = common::start(stats, |app| app.google = Some(common::google::fixture("http://127.0.0.1:1"))).await;
    for path in ["/nope", "/sign-in"] {
        let r = t.get(path).await;
        let policy = csp(&r);
        for directive in ["script-src", "img-src", "connect-src"] {
            assert!(sources(&policy, directive).split(' ').any(|s| s == "https://stats.example"), "{path} {directive}: {policy}");
        }
        for directive in ["default-src", "style-src", "frame-src", "form-action"] {
            assert!(!sources(&policy, directive).contains("stats"), "{path} {directive}: {policy}");
        }
        assert!(r.text().await.unwrap().contains(r#"src="https://stats.example/count.js""#), "{path}");
    }
    assert!(csp(&t.get("/sign-in").await).contains("https://accounts.google.com/gsi/client"));
}

#[tokio::test]
async fn static_files_are_served() {
    let t = common::spawn().await;
    let r = t.get("/static/favicon.png").await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "image/png");
    assert!(r.headers().get("cache-control").is_none());
}

/// The exam page fetches every figure ahead, so the paper still works offline.
#[tokio::test]
async fn figures_may_be_kept_by_the_browser() {
    let figures = common::TempDir::new();
    std::fs::create_dir_all(figures.path().join("qimg/nta")).unwrap();
    std::fs::write(figures.path().join("qimg/a.webp"), b"x").unwrap();
    std::fs::write(figures.path().join("qimg/nta/a.webp"), b"x").unwrap();
    let t = common::spawn_with(|cfg| cfg.static_dir = figures.path().into()).await;
    for path in ["/static/qimg/a.webp", "/static/qimg/nta/a.webp"] {
        let r = t.get(path).await;
        assert_eq!((r.status().as_u16(), r.headers()["cache-control"].to_str().unwrap()), (200, "public, max-age=604800"));
    }
    assert!(t.get("/static/qimg/none.webp").await.headers().get("cache-control").is_none());
}

#[tokio::test]
async fn bank_is_attached_on_every_connection() {
    let t = common::spawn().await;
    for _ in 0..20 {
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM bank.questions").fetch_one(&t.ctx.db).await.unwrap();
        assert!(n > 0);
    }
}

/// Repeated queries can share one connection, so this holds every connection at once.
#[tokio::test]
async fn every_connection_has_the_bank_and_the_same_settings() {
    let t = common::spawn().await;
    let mut held = Vec::new();
    for _ in 0..t.ctx.db.options().get_max_connections() {
        held.push(t.ctx.db.acquire().await.unwrap());
    }
    assert!(held.len() > 1);
    for conn in &mut held {
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM bank.questions").fetch_one(&mut **conn).await.unwrap();
        let keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys").fetch_one(&mut **conn).await.unwrap();
        let busy: i64 = sqlx::query_scalar("PRAGMA busy_timeout").fetch_one(&mut **conn).await.unwrap();
        let journal: String = sqlx::query_scalar("PRAGMA main.journal_mode").fetch_one(&mut **conn).await.unwrap();
        assert_eq!((n, keys, busy, journal.as_str()), (150, 1, 5000, "wal"));
    }
}

#[tokio::test]
async fn bank_cannot_be_written() {
    let t = common::spawn().await;
    let err = sqlx::query("DELETE FROM bank.questions").execute(&t.ctx.db).await.unwrap_err();
    assert!(err.to_string().contains("readonly"), "{err}");
}

#[tokio::test]
async fn new_database_has_the_student_tables() {
    let t = common::spawn().await;
    for table in [
        "users", "sessions", "start_units", "papers", "paper_questions", "attempts", "answers", "practice", "tries", "retries",
    ] {
        assert_eq!(t.count(table).await, 0, "{table}");
    }
}

#[tokio::test]
async fn reopening_keeps_student_data() {
    let dir = common::TempDir::new();
    common::make_bank(&dir.path().join("bank.db")).await;
    let cfg = common::config(dir.path(), "127.0.0.1:1");
    let first = App::open(cfg.clone(), Clock::default()).await.unwrap();
    sqlx::query("INSERT INTO users(id,name,created_at) VALUES('u','Asha',0)").execute(&first.db).await.unwrap();
    first.db.close().await;

    let again = App::open(cfg, Clock::default()).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM users").fetch_one(&again.db).await.unwrap();
    assert_eq!(name, "Asha");
}

#[tokio::test]
async fn missing_bank_stops_startup_at_once() {
    let dir = common::TempDir::new();
    let bank = dir.path().join("bank.db");
    let opened = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        App::open(common::config(dir.path(), "127.0.0.1:1"), Clock::default()),
    )
    .await
    .expect("must not wait for the pool to give up");
    let err = opened.err().expect("startup must fail");
    assert!(format!("{err:#}").contains("bank.db"), "{err:#}");
    assert!(!bank.exists(), "an empty bank must not be created");
}

#[tokio::test]
async fn a_bank_without_questions_stops_startup() {
    let dir = common::TempDir::new();
    std::fs::write(dir.path().join("bank.db"), b"").unwrap();
    let opened = App::open(common::config(dir.path(), "127.0.0.1:1"), Clock::default()).await;
    assert!(opened.is_err());
}

#[tokio::test]
async fn test_login_on_a_public_address_stops_startup() {
    let dir = common::TempDir::new();
    common::make_bank(&dir.path().join("bank.db")).await;
    let err = App::open(common::config(dir.path(), "0.0.0.0:8080"), Clock::default()).await.err().expect("startup must fail");
    assert!(format!("{err:#}").contains("test login"), "{err:#}");
}

#[tokio::test]
async fn questions_keep_the_order_asked_for() {
    let t = common::spawn().await;
    let got = questions(&t.ctx.db, &[101, 3, 125, 1]).await.unwrap();
    assert_eq!(got.iter().map(|q| q.id).collect::<Vec<_>>(), [101, 3, 125, 1]);

    let mcq = &got[1];
    assert_eq!((mcq.kind, mcq.unit_id, mcq.unit.as_str(), mcq.subject.as_str()), (Kind::Mcq, 1, "Unit 1", "Physics"));
    assert_eq!(mcq.options, ["Option A of 3", "Option B of 3", "Option C of 3", "Option D of 3"]);
    assert_eq!((mcq.answer.as_deref(), mcq.difficulty.as_str(), mcq.year), (Some("C"), "Hard", 2025));

    let unverified = &got[2];
    assert_eq!((unverified.kind, unverified.answer.as_deref()), (Kind::Num, None));
    assert!(unverified.options.is_empty());
}

#[tokio::test]
async fn a_question_missing_from_the_bank_is_an_error() {
    let t = common::spawn().await;
    let got = questions(&t.ctx.db, &[1, 9999]).await;
    assert!(matches!(&got, Err(Error::Internal(e)) if e.to_string().contains("9999")), "{got:?}");
    assert!(questions(&t.ctx.db, &[]).await.unwrap().is_empty());
}
