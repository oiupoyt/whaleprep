mod common;

use common::{TestApp, spawn};
use reqwest::Response;
use serde_json::{Value, json};

async fn mark(t: &TestApp, qid: i64, value: &str) -> Response {
    t.post_json("/api/guest/mark", json!({ "qid": qid, "value": value })).await
}

fn quiet(r: &Response) {
    assert_eq!(r.headers()["cache-control"], "no-store");
    assert!(r.headers().get("set-cookie").is_none());
}

async fn snapshot(t: &TestApp) -> Vec<(String, i64)> {
    let tables: Vec<String> = sqlx::query_scalar("SELECT name FROM main.sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .fetch_all(&t.ctx.db)
        .await
        .unwrap();
    let mut counts = Vec::new();
    for table in tables {
        counts.push((table.clone(), t.count(&table).await));
    }
    counts
}

// Units

#[tokio::test]
async fn a_unit_lists_its_usable_practice_questions() {
    let t = spawn().await;
    let r = t.get("/api/guest/units/1").await;
    quiet(&r);
    assert_eq!(r.status(), 200);
    let ids: Vec<i64> = r.json().await.unwrap();
    assert_eq!(ids, (1..=25).collect::<Vec<_>>());
}

#[tokio::test]
async fn a_syllabus_or_answer_gap_leaves_the_list() {
    let t = spawn().await;
    t.edit_bank("UPDATE questions SET answer=NULL WHERE id=1; UPDATE questions SET in_syllabus=0 WHERE id=2").await;
    let ids: Vec<i64> = t.get("/api/guest/units/1").await.json().await.unwrap();
    assert_eq!(ids, (3..=25).collect::<Vec<_>>());
}

#[tokio::test]
async fn an_unknown_unit_is_not_found() {
    let t = spawn().await;
    for id in ["61", "999", "x"] {
        let r = t.get(&format!("/api/guest/units/{id}")).await;
        quiet(&r);
        assert_eq!(r.status(), 404, "{id}");
        assert_eq!(r.json::<Value>().await.unwrap()["code"], "not_found");
    }
}

#[tokio::test]
async fn a_unit_with_nothing_to_ask_has_no_ids() {
    let t = spawn().await;
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE topic_id=2").await;
    let r = t.get("/api/guest/units/2").await;
    quiet(&r);
    assert_eq!((r.status().as_u16(), r.json::<Vec<i64>>().await.unwrap()), (200, vec![]));
}

// Questions

#[tokio::test]
async fn questions_come_asked_without_answers_or_solutions() {
    let t = spawn().await;
    let r = t.get("/api/guest/questions?ids=1,21,120").await;
    quiet(&r);
    assert_eq!(r.status(), 200);
    let raw = r.text().await.unwrap();
    assert!(!raw.contains("FIXTURE-SOLUTION") && !raw.contains("\"answer\"") && !raw.contains("\"solution\""), "{raw}");
    let body: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        body,
        json!([
            {
                "id": 1, "source": "JEE Main, 22 January 2025, morning shift", "subject": "Physics", "unit": "Unit 1", "kind": "mcq",
                "stem": r"<p>Question 1: \(x_{0}\)</p>",
                "options": ["Option A of 1", "Option B of 1", "Option C of 1", "Option D of 1"]
            },
            {
                "id": 21, "source": "JEE Main, 22 January 2025, morning shift", "subject": "Physics", "unit": "Unit 1", "kind": "num",
                "stem": r"<p>Question 21: \(x_{20}\)</p>", "options": []
            }
        ])
    );
}

#[tokio::test]
async fn questions_never_come_more_than_ten() {
    let t = spawn().await;
    let ids: Vec<String> = (1..=25).map(|id| id.to_string()).collect();
    let body: Vec<Value> = t.get(&format!("/api/guest/questions?ids={}", ids.join(","))).await.json().await.unwrap();
    assert_eq!(body.iter().map(|q| q["id"].as_i64().unwrap()).collect::<Vec<_>>(), (1..=10).collect::<Vec<_>>());
}

#[tokio::test]
async fn questions_skip_unusable_and_unknown_ids() {
    let t = spawn().await;
    t.edit_bank("UPDATE questions SET answer=NULL WHERE id=2; UPDATE questions SET in_syllabus=0 WHERE id=3").await;
    let body: Vec<Value> = t.get("/api/guest/questions?ids=1,2,3,999,120").await.json().await.unwrap();
    assert_eq!(body.iter().map(|q| q["id"].as_i64().unwrap()).collect::<Vec<_>>(), [1]);
}

#[tokio::test]
async fn questions_with_no_ids_or_bad_ids() {
    let t = spawn().await;
    let r = t.get("/api/guest/questions").await;
    quiet(&r);
    assert_eq!((r.status().as_u16(), r.json::<Vec<Value>>().await.unwrap()), (200, vec![]));
    for query in ["ids=x", "ids=1,x", "ids=1,,2"] {
        let r = t.get(&format!("/api/guest/questions?{query}")).await;
        quiet(&r);
        assert_eq!(r.status(), 422, "{query}");
        assert_eq!(r.json::<Value>().await.unwrap()["code"], "bad_input");
    }
}

// Marking

#[tokio::test]
async fn a_right_answer_is_marked() {
    let t = spawn().await;
    let r = mark(&t, 1, "A").await;
    quiet(&r);
    assert_eq!(r.status(), 200);
    assert_eq!(
        r.json::<Value>().await.unwrap(),
        json!({
            "right": true, "answer": "A",
            "solution_html": "<p>FIXTURE-SOLUTION 1</p>", "marks": 4, "unit_id": 1
        })
    );
}

#[tokio::test]
async fn a_wrong_answer_shows_the_answer_and_solution() {
    let t = spawn().await;
    let r = mark(&t, 1, "B").await;
    quiet(&r);
    assert_eq!(r.status(), 200);
    assert_eq!(
        r.json::<Value>().await.unwrap(),
        json!({
            "right": false, "answer": "A",
            "solution_html": "<p>FIXTURE-SOLUTION 1</p>", "marks": -1, "unit_id": 1
        })
    );
}

#[tokio::test]
async fn a_number_is_marked_like_a_practice_answer() {
    let t = spawn().await;
    let right: Value = mark(&t, 21, "20.5").await.json().await.unwrap();
    assert_eq!((&right["right"], &right["marks"], &right["unit_id"]), (&json!(true), &json!(4), &json!(1)));
    let wrong: Value = mark(&t, 21, "20").await.json().await.unwrap();
    assert_eq!((&wrong["right"], &wrong["marks"]), (&json!(false), &json!(-1)));
    let near: Value = mark(&t, 21, "20.52").await.json().await.unwrap();
    assert_eq!((&near["right"], &near["marks"], &near["answer"]), (&json!(true), &json!(4), &json!("20.5")));
}

#[tokio::test]
async fn impossible_or_missing_answers_are_refused() {
    let t = spawn().await;
    for (qid, value, message) in [
        (1, "", "Pick one of the four answers."),
        (1, "E", "Pick one of the four answers."),
        (1, "a", "Pick one of the four answers."),
        (21, "", "Enter a number, such as 12 or 3.5."),
    ] {
        let r = mark(&t, qid, value).await;
        quiet(&r);
        assert_eq!(r.status(), 422, "{qid} {value:?}");
        let body: Value = r.json().await.unwrap();
        assert_eq!((body["code"].as_str().unwrap(), body["error"].as_str().unwrap()), ("bad_input", message), "{qid} {value:?}");
    }
    for value in ["abc", "1e5", "12."] {
        let r = mark(&t, 21, value).await;
        assert_eq!(r.status(), 422, "{value}");
        assert!(r.json::<Value>().await.unwrap()["error"].as_str().unwrap().starts_with("Enter a number, such as 12 or 3.5."));
    }
    for qid in [999, 120] {
        let r = mark(&t, qid, "A").await;
        quiet(&r);
        assert_eq!(r.status(), 404, "{qid}");
        assert_eq!(r.json::<Value>().await.unwrap()["code"], "not_found");
    }
}

#[tokio::test]
async fn a_body_that_cannot_be_read_is_bad_input() {
    let t = spawn().await;
    let r = t.post_json("/api/guest/mark", json!({ "qid": 1 })).await;
    assert_eq!(r.status(), 422);
    assert_eq!(r.json::<Value>().await.unwrap()["code"], "bad_input");
}

#[tokio::test]
async fn guest_calls_need_no_account_and_write_nothing() {
    let t = spawn().await;
    let before = snapshot(&t).await;
    let r = t.get("/api/guest/units/1").await;
    quiet(&r);
    let r = t.get("/api/guest/questions?ids=1,2,3").await;
    quiet(&r);
    for (qid, value) in [(1, "A"), (1, "B"), (21, "20.5"), (21, "abc"), (999, "A")] {
        let r = mark(&t, qid, value).await;
        quiet(&r);
    }
    assert_eq!(snapshot(&t).await, before);
}

#[tokio::test]
async fn a_signed_in_cookie_changes_nothing() {
    let t = spawn().await;
    let c = t.login("Asha").await;
    let before = snapshot(&t).await;
    let r = c.get("/api/guest/units/1").await;
    quiet(&r);
    let r = c.post_json("/api/guest/mark", json!({ "qid": 1, "value": "A" })).await;
    quiet(&r);
    assert_eq!(r.status(), 200);
    assert_eq!(snapshot(&t).await, before);
}

// Pages

#[tokio::test]
async fn guest_pages_are_open_and_have_guest_tabs() {
    let t = spawn().await;
    for path in ["/guest", "/guest/practice", "/guest/practice?unit=1", "/guest/practice?retry", "/guest/papers"] {
        let r = t.get(path).await;
        quiet(&r);
        assert_eq!(r.status(), 200, "{path}");
        let page = r.text().await.unwrap();
        for name in ["Voyage", "Practice", "Papers", "Sign in"] {
            assert!(page.contains(&format!(">{name}<")), "{path} lacks {name}");
        }
    }
    let home = t.get("/guest").await.text().await.unwrap();
    assert!(home.contains("data-stop") && home.contains("data-start") && home.contains("Delete my progress"), "{home}");
    assert!(home.contains("Your progress is kept on this device only. Clearing the browser deletes it."));
    assert!(home.contains("Signing in does not carry this progress over."));
    let start = t.get("/guest/practice").await.text().await.unwrap();
    assert!(start.contains("guest-data") && start.contains("/guest/practice?unit=1"), "{start}");
    let session = t.get("/guest/practice?unit=1").await.text().await.unwrap();
    assert!(session.contains("Unit 1") && session.contains("practice-body"), "{session}");
    let papers = t.get("/guest/papers").await.text().await.unwrap();
    assert!(papers.contains("Papers need an account."), "{papers}");
    assert_eq!(t.get("/guest/practice?unit=999").await.status(), 404);
}

#[tokio::test]
async fn visitor_links_to_guest_practice() {
    let t = spawn().await;
    let landing = t.get("/").await.text().await.unwrap();
    assert!(landing.contains(r#"href="/guest">Practise without an account</a>"#), "{landing}");
    let sign_in = t.get("/sign-in").await.text().await.unwrap();
    assert!(sign_in.contains(r#"href="/guest">Practise without an account</a>"#), "{sign_in}");
    let privacy = t.get("/privacy").await.text().await.unwrap();
    assert!(
        privacy.contains("Practice without an account keeps its progress in this browser only. The server marks answers but stores nothing about you, and those pages are not counted."),
        "{privacy}"
    );
}

#[tokio::test]
async fn marking_a_question_out_of_practice_is_not_found() {
    let t = spawn().await;
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE id=1; UPDATE questions SET answer=NULL WHERE id=2").await;
    for qid in [1, 2] {
        let r = mark(&t, qid, "A").await;
        quiet(&r);
        assert_eq!(r.status(), 404, "{qid}");
        assert_eq!(r.json::<Value>().await.unwrap()["code"], "not_found");
    }
}

#[tokio::test]
async fn guest_error_pages_are_not_counted_and_show_guest_tabs() {
    let t = common::spawn_with(|cfg| cfg.stats_origin = Some("https://stats.example".into())).await;
    let r = t.get("/guest/practice?unit=999").await;
    quiet(&r);
    assert_eq!(r.status(), 404);
    let page = r.text().await.unwrap();
    assert!(!page.contains("count.js"), "{page}");
    for name in ["Voyage", "Practice", "Papers", "Sign in"] {
        assert!(page.contains(&format!(">{name}<")), "{page} lacks {name}");
    }
}

#[tokio::test]
async fn guest_pages_are_not_counted_and_signed_in_students_go_home() {
    let t = common::spawn_with(|cfg| cfg.stats_origin = Some("https://stats.example".into())).await;
    for path in ["/guest", "/guest/practice", "/guest/practice?unit=1", "/guest/practice?retry", "/guest/papers"] {
        let page = t.get(path).await.text().await.unwrap();
        assert!(!page.contains("count.js"), "{path} is counted");
    }
    let landing = t.get("/").await.text().await.unwrap();
    assert!(landing.contains("count.js"));
    let c = t.login("Asha").await;
    for path in ["/guest", "/guest/practice", "/guest/practice?unit=1"] {
        let r = c.get(path).await;
        assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, "/"), "{path}");
    }
    let page = c.get("/papers").await.text().await.unwrap();
    assert!(!page.contains("Papers need an account."));
}
