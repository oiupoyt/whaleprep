mod common;

use std::time::Duration;

use common::start;
use whaleprep::web::busy::Gate;

#[tokio::test]
async fn a_full_house_turns_people_away_politely() {
    let t = start(|_| {}, |app| app.gate = Gate::new(0, Duration::from_millis(50))).await;
    let page = t.get("/guest").await;
    assert_eq!((page.status().as_u16(), page.headers()["retry-after"].to_str().unwrap(), page.headers()["cache-control"].to_str().unwrap()), (503, "5", "no-store"));
    assert!(page.headers().contains_key("content-security-policy"));
    assert!(page.text().await.unwrap().contains("WhalePrep is very busy"));
    let api = t.get("/api/guest/questions?ids=1").await;
    assert_eq!(api.status(), 503);
    assert_eq!(api.json::<serde_json::Value>().await.unwrap()["code"], "busy");
}

#[tokio::test]
async fn exams_files_and_the_health_check_always_get_in() {
    let t = start(|_| {}, |app| app.gate = Gate::new(0, Duration::from_millis(50))).await;
    assert_eq!(t.get("/healthz").await.status(), 200);
    assert_eq!(t.get("/static/css/base.css").await.status(), 200);
    // 401, not 503: it got as far as asking who this is.
    assert_eq!(t.post_json("/api/attempts/x/answers", serde_json::json!({ "answers": [] })).await.status(), 401);
}

#[tokio::test]
async fn a_turn_is_given_back() {
    let t = start(|_| {}, |app| app.gate = Gate::new(1, Duration::from_millis(500))).await;
    for _ in 0..5 {
        assert_eq!(t.get("/guest").await.status(), 200);
    }
}
