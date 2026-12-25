mod common;

use common::{TestApp, spawn};
use serde_json::json;

async fn report(t: &TestApp, qid: i64, reason: &str) -> u16 {
    let r = t.post_json("/api/report", json!({ "qid": qid, "reason": reason })).await;
    assert!(r.headers().get("set-cookie").is_none());
    r.status().as_u16()
}

#[tokio::test]
async fn anyone_can_report_a_question() {
    let t = spawn().await;
    for reason in ["answer", "solution", "text"] {
        assert_eq!(report(&t, 1, reason).await, 200);
    }
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT qid, reason FROM reports ORDER BY id").fetch_all(&t.ctx.db).await.unwrap();
    assert_eq!(rows, [(1, "answer".into()), (1, "solution".into()), (1, "text".into())]);
}

#[tokio::test]
async fn a_report_needs_a_real_question_and_reason() {
    let t = spawn().await;
    assert_eq!(report(&t, 999_999, "answer").await, 404);
    assert_eq!(report(&t, 1, "I dislike it").await, 422);
    assert_eq!(t.count("reports").await, 0);
}

#[tokio::test]
async fn a_flood_of_reports_is_stopped() {
    let t = spawn().await;
    let now = t.ctx.clock.now();
    sqlx::query("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<499) INSERT INTO reports(qid,reason,at) SELECT 1,'text',? FROM n").bind(now).execute(&t.ctx.db).await.unwrap();
    assert_eq!(report(&t, 1, "answer").await, 200);
    assert_eq!(report(&t, 1, "answer").await, 429);
}
