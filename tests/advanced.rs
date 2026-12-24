mod common;

use std::collections::HashSet;

use common::exam::script_data;
use common::papers::user;
use common::{Client, TestApp, spawn};
use reqwest::Response;
use serde_json::{Value, json};

async fn answer_in(c: &Client, unit: i64, qid: i64, value: &str) -> Response {
    let p = c.practise(&format!("unit={unit}")).await;
    c.answer_raw(&p, qid, value).await
}

async fn guest_mark(t: &TestApp, qid: i64, value: &str) -> Response {
    t.post_json("/api/guest/mark", json!({ "qid": qid, "value": value })).await
}

fn voyage(page: &str) -> Value {
    script_data(page, "voyage-data")
}

fn guest(page: &str) -> Value {
    script_data(page, "guest-data")
}

fn ids(data: &Value) -> Vec<i64> {
    data["islands"].as_array().unwrap().iter().map(|island| island["unit_id"].as_i64().unwrap()).collect()
}

fn unit_ids(data: &Value) -> Vec<i64> {
    data["units"].as_array().unwrap().iter().map(|unit| unit["id"].as_i64().unwrap()).collect()
}

fn question_ids(data: &Value) -> HashSet<i64> {
    data["questions"].as_array().unwrap().iter().map(|q| q["id"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn advanced_sessions_take_their_exam_from_the_unit() {
    let (_, c) = user().await;
    let p = c.practise("unit=1001").await;
    let data = c.session(&p).await;
    assert_eq!((&data["exam"], &data["unit_id"]), (&json!("advanced"), &json!(1001)));
    assert_eq!((&data["map_url"], &data["again_url"]), (&json!("/?exam=advanced"), &Value::Null));
    assert_eq!(question_ids(&data), HashSet::from([20001, 20002, 20003]));
    let multi = data["questions"].as_array().unwrap().iter().find(|q| q["id"] == 20003).unwrap();
    assert_eq!(multi["kind"], "multi");
    assert_eq!(multi["source"], "JEE Advanced 2020, Paper 2");
    assert_eq!(multi["options"].as_array().unwrap().len(), 4);
    let mcq = data["questions"].as_array().unwrap().iter().find(|q| q["id"] == 20001).unwrap();
    assert_eq!(mcq["source"], "JEE Advanced 2019, Paper 1");

    let r = c.post_fields("/practice?exam=advanced", "unit=1").await;
    assert_eq!(r.status(), 303);
    let main = r.headers()["location"].to_str().unwrap().strip_prefix("/practice/").unwrap().to_string();
    let data = c.session(&main).await;
    assert_eq!((&data["exam"], &data["unit_id"]), (&json!("main"), &json!(1)));
    assert_eq!((&data["map_url"], &data["again_url"]), (&json!("/"), &Value::Null));
}

#[tokio::test]
async fn marks_for_each_kind_match_the_spec() {
    let (t, c) = user().await;
    for (qid, value, right, marks, answer) in [
        (20001, "A", true, 4, "A"),
        (20001, "B", false, -1, "A"),
        (20002, "12.5", true, 4, "12.5"),
        (20002, "13", false, 0, "12.5"),
    ] {
        let r = answer_in(&c, 1001, qid, value).await;
        assert_eq!(r.status(), 200, "{qid} {value}");
        let body: Value = r.json().await.unwrap();
        assert_eq!((&body["right"], &body["answer"]), (&json!(right), &json!(answer)), "{qid} {value}");
        let row: (i64, i64) = sqlx::query_as("SELECT is_right, marks FROM tries WHERE qid=? ORDER BY id DESC LIMIT 1")
            .bind(qid)
            .fetch_one(&t.ctx.db)
            .await
            .unwrap();
        assert_eq!(row, (i64::from(right), marks), "{qid} {value}");
    }
}

#[tokio::test]
async fn partial_multi_answers_are_not_right() {
    let (t, c) = user().await;
    for (value, right, marks) in [
        ("ABD", true, 4),
        ("AD", false, 2),
        ("A", false, 1),
        ("B", false, 1),
        ("ABC", false, -2),
        ("CD", false, -2),
        ("C", false, -2),
    ] {
        let r = answer_in(&c, 1001, 20003, value).await;
        assert_eq!(r.status(), 200, "{value}");
        let body: Value = r.json().await.unwrap();
        assert_eq!((&body["right"], &body["answer"], &body["solution_html"]), (&json!(right), &json!("ABD"), &json!("")), "{value}");
        let row: (i64, i64) = sqlx::query_as("SELECT is_right, marks FROM tries WHERE qid=20003 ORDER BY id DESC LIMIT 1")
            .fetch_one(&t.ctx.db)
            .await
            .unwrap();
        assert_eq!(row, (i64::from(right), marks), "{value}");
    }
    assert!(t.count("retries").await > 0, "a partial answer is a mistake");
    for (value, right, marks) in [("AC", true, 4), ("A", false, 1), ("B", false, -2), ("ABC", false, -2)] {
        let r = answer_in(&c, 1005, 20005, value).await;
        assert_eq!(r.status(), 200, "{value}");
        let body: Value = r.json().await.unwrap();
        assert_eq!((&body["right"], &body["answer"]), (&json!(right), &json!("AC")), "{value}");
        let row: (i64, i64) = sqlx::query_as("SELECT is_right, marks FROM tries WHERE qid=20005 ORDER BY id DESC LIMIT 1")
            .fetch_one(&t.ctx.db)
            .await
            .unwrap();
        assert_eq!(row, (i64::from(right), marks), "{value}");
    }
    for value in ["", "E", "a", "AB ", "BA", "AA", "ABCDE"] {
        let r = answer_in(&c, 1001, 20003, value).await;
        assert_eq!(r.status(), 422, "{value:?}");
        let body: Value = r.json().await.unwrap();
        assert_eq!((body["code"].as_str(), body["error"].as_str()), (Some("bad_input"), Some("Pick one or more of the four answers.")), "{value:?}");
    }
}

#[tokio::test]
async fn guest_marks_multi_and_numbers_like_practice() {
    let t = spawn().await;
    for (qid, value, right, marks, answer) in [
        (20001, "A", true, 4, "A"),
        (20001, "B", false, -1, "A"),
        (20002, "12.5", true, 4, "12.5"),
        (20002, "13", false, 0, "12.5"),
        (20003, "ABD", true, 4, "ABD"),
        (20003, "AD", false, 2, "ABD"),
        (20003, "A", false, 1, "ABD"),
        (20003, "ABC", false, -2, "ABD"),
        (20003, "C", false, -2, "ABD"),
        (20005, "AC", true, 4, "AC"),
        (20005, "A", false, 1, "AC"),
        (20005, "B", false, -2, "AC"),
    ] {
        let r = guest_mark(&t, qid, value).await;
        assert_eq!(r.status(), 200, "{qid} {value}");
        let body: Value = r.json().await.unwrap();
        assert_eq!(
            body,
            json!({ "right": right, "answer": answer, "solution_html": "", "marks": marks, "unit_id": if qid == 20005 { 1005 } else { 1001 } }),
            "{qid} {value}"
        );
    }
    for value in ["", "E", "a", "AB ", "BA", "AA", "ABCDE"] {
        let r = guest_mark(&t, 20003, value).await;
        assert_eq!(r.status(), 422, "{value:?}");
        let body: Value = r.json().await.unwrap();
        assert_eq!((body["code"].as_str(), body["error"].as_str()), (Some("bad_input"), Some("Pick one or more of the four answers.")), "{value:?}");
    }
}

#[tokio::test]
async fn advanced_questions_say_where_they_are_from() {
    let t = spawn().await;
    let r = t.get("/api/guest/questions?ids=20001,20002,20003,20004,20005").await;
    assert_eq!(r.status(), 200);
    let raw = r.text().await.unwrap();
    assert!(!raw.contains("FIXTURE-SOLUTION") && !raw.contains("\"answer\"") && !raw.contains("\"solution\""), "{raw}");
    let body: Vec<Value> = serde_json::from_str(&raw).unwrap();
    assert_eq!(body.len(), 5);
    assert_eq!(
        body[0],
        json!({
            "id": 20001, "source": "JEE Advanced 2019, Paper 1", "subject": "Physics", "unit": "Unit 1", "kind": "mcq",
            "stem": r"<p>Advanced MCQ 20001: \(x_{0}\)</p>",
            "options": ["Option A of 20001", "Option B of 20001", "Option C of 20001", "Option D of 20001"]
        })
    );
    assert_eq!(
        body[2],
        json!({
            "id": 20003, "source": "JEE Advanced 2020, Paper 2", "subject": "Physics", "unit": "Unit 1", "kind": "multi",
            "stem": r"<p>Advanced MULTI 20003: \(x_{2}\)</p>",
            "options": ["Option A of 20003", "Option B of 20003", "Option C of 20003", "Option D of 20003"]
        })
    );
    assert_eq!((body[1]["kind"].clone(), body[1]["source"].clone()), (json!("num"), json!("JEE Advanced 2019, Paper 1")));
    assert_eq!((body[3]["kind"].clone(), body[3]["source"].clone()), (json!("mcq"), json!("JEE Advanced 2016, Paper 1")));
    assert_eq!((body[4]["kind"].clone(), body[4]["source"].clone()), (json!("multi"), json!("JEE Advanced 2016, Paper 1")));
}

#[tokio::test]
async fn both_exams_have_their_own_maps() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "skip=1").await;
    let main = voyage(&c.page("/").await);
    assert_eq!(main["exam"], "main");
    assert_eq!(ids(&main), [1, 2, 3, 4, 5, 6]);
    assert_eq!(main["next"]["unit_id"], 1);
    let advanced = voyage(&c.page("/?exam=advanced").await);
    assert_eq!(advanced["exam"], "advanced");
    assert_eq!(ids(&advanced), [1001, 1005]);
    assert_eq!(advanced["next"]["unit_id"], 1001);
    assert_eq!(advanced["current"], Value::Null);
    for query in ["?exam=main", "?exam=ADVANCED", "?exam=other", "?exam=advanced%20"] {
        let other = voyage(&c.page(&format!("/{query}")).await);
        assert_eq!((&other["exam"], ids(&other)), (&json!("main"), vec![1, 2, 3, 4, 5, 6]), "{query}");
    }

    let now = t.clock.now();
    t.tried("Asha", 1001, &[true; 20], now).await;
    let advanced = voyage(&c.page("/?exam=advanced").await);
    let island = advanced["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 1001).unwrap();
    assert_eq!((&island["stage"], &island["accuracy"], &island["tries"]), (&json!(4), &json!(100), &json!(20)));
    assert_eq!(advanced["current"], 1001);
    assert_eq!(advanced["next"]["unit_id"], 1005);
    let main = voyage(&c.page("/").await);
    let island = main["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 1).unwrap();
    assert_eq!((&island["stage"], &island["accuracy"], &island["tries"]), (&json!(0), &Value::Null, &json!(0)));
    assert_eq!(main["current"], Value::Null);
    assert_eq!(main["next"]["unit_id"], 1);
    assert_eq!(c.me().await["week"]["done"], 1, "the week counts both exams");

    t.tried("Asha", 1, &[true], now).await;
    let main = voyage(&c.page("/").await);
    let island = main["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 1).unwrap();
    assert_eq!((&island["stage"], &island["tries"]), (&json!(3), &json!(1)));
    assert_eq!(main["current"], 1);
    let advanced = voyage(&c.page("/?exam=advanced").await);
    let island = advanced["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 1001).unwrap();
    assert_eq!((&island["stage"], &island["accuracy"], &island["tries"]), (&json!(4), &json!(100), &json!(20)));
    assert_eq!(advanced["current"], 1001);
}

#[tokio::test]
async fn a_retry_session_can_mix_exams() {
    let (t, c) = user().await;
    let p = c.practise("unit=1001").await;
    assert_eq!(c.answer_raw(&p, 20003, "C").await.status(), 200);
    let p = c.practise("unit=1").await;
    let q = c.session_ids(&p).await[0];
    c.answer(&p, q, &t.wrong(q).await).await;
    t.next_day(1);
    let p = c.practise("source=retry").await;
    let data = c.session(&p).await;
    assert_eq!((&data["unit_id"], &data["exam"]), (&Value::Null, &json!("main")));
    assert_eq!((&data["map_url"], &data["again_url"]), (&json!("/"), &Value::Null));
    let ids = question_ids(&data);
    assert!(ids.contains(&q) && ids.contains(&20003), "{ids:?}");
    let reply = c.answer(&p, 20003, "ABD").await;
    assert_eq!(reply["right"], true);
    let marks: i64 = sqlx::query_scalar("SELECT marks FROM tries WHERE qid=20003 ORDER BY id DESC LIMIT 1").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(marks, 4);
}

#[tokio::test]
async fn practice_pages_follow_the_exam_in_the_address() {
    let (t, c) = user().await;
    let main = c.page("/practice").await;
    assert!(main.contains(r#"name="unit" value="1""#) && !main.contains(r#"name="unit" value="1001""#), "{main}");
    let advanced = c.page("/practice?exam=advanced").await;
    assert!(advanced.contains(r#"name="unit" value="1001""#) && advanced.contains(r#"name="unit" value="1005""#), "{advanced}");
    assert!(!advanced.contains(r#"name="unit" value="1""#) && !advanced.contains(r#"name="unit" value="5""#), "{advanced}");
    let other = c.page("/practice?exam=other").await;
    assert!(other.contains(r#"name="unit" value="1""#) && !other.contains(r#"name="unit" value="1001""#), "{other}");

    // Opening a link must not start a session: only the form does.
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM practice").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(c.get("/practice?unit=1001&exam=advanced").await.status(), 200);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM practice").fetch_one(&t.ctx.db).await.unwrap(), before);
}

#[tokio::test]
async fn guest_pages_and_units_follow_the_exam() {
    let t = spawn().await;
    let main = guest(&t.get("/guest").await.text().await.unwrap());
    assert_eq!((&main["exam"], unit_ids(&main)), (&json!("main"), vec![1, 2, 3, 4, 5, 6]));
    let advanced = guest(&t.get("/guest?exam=advanced").await.text().await.unwrap());
    assert_eq!((&advanced["exam"], unit_ids(&advanced)), (&json!("advanced"), vec![1001, 1005]));
    let other = guest(&t.get("/guest?exam=else").await.text().await.unwrap());
    assert_eq!((&other["exam"], unit_ids(&other)), (&json!("main"), vec![1, 2, 3, 4, 5, 6]));

    let start = t.get("/guest/practice").await.text().await.unwrap();
    let data = guest(&start);
    assert_eq!((&data["exam"], unit_ids(&data)), (&json!("main"), vec![1, 2, 3, 4, 5, 6]));
    let start = t.get("/guest/practice?exam=advanced").await.text().await.unwrap();
    let data = guest(&start);
    assert_eq!((&data["exam"], unit_ids(&data)), (&json!("advanced"), vec![1001, 1005]));
    assert!(start.contains(r#"data-unit="1001""#) && start.contains(r#"data-unit="1005""#), "{start}");
    assert!(!start.contains(r#"data-unit="1""#) && !start.contains("Chemistry"), "{start}");

    let page = t.get("/guest/practice?exam=advanced&unit=1001").await.text().await.unwrap();
    let data = guest(&page);
    assert_eq!((&data["exam"], &data["unit"], &data["retry"]), (&json!("advanced"), &json!(1001), &json!(false)));
    assert_eq!((&data["map_url"], &data["again_url"]), (&json!("/guest?exam=advanced"), &json!("/guest/practice?unit=1001&exam=advanced")));
    assert_eq!(unit_ids(&data), [1001, 1005]);
    assert!(page.contains("Unit 1") && !page.contains("FIXTURE-SOLUTION"), "{page}");

    let data = guest(&t.get("/guest/practice?unit=1001&exam=main").await.text().await.unwrap());
    assert_eq!((&data["exam"], &data["unit"]), (&json!("advanced"), &json!(1001)), "the unit decides the exam");
    let data = guest(&t.get("/guest/practice?unit=1005").await.text().await.unwrap());
    assert_eq!((&data["exam"], &data["unit"]), (&json!("advanced"), &json!(1005)));
    let data = guest(&t.get("/guest/practice?unit=1").await.text().await.unwrap());
    assert_eq!((&data["exam"], &data["map_url"], &data["again_url"]), (&json!("main"), &json!("/guest"), &json!("/guest/practice?unit=1")));
    let data = guest(&t.get("/guest/practice?retry&exam=advanced").await.text().await.unwrap());
    assert_eq!((&data["exam"], &data["unit"], &data["retry"]), (&json!("advanced"), &Value::Null, &json!(true)));
    assert_eq!((&data["map_url"], &data["again_url"]), (&json!("/guest?exam=advanced"), &Value::Null));
    assert_eq!(unit_ids(&data), [1001, 1005]);

    assert_eq!(t.get("/guest/practice?unit=999").await.status(), 404);
    assert_eq!(t.get("/guest/practice?unit=x").await.status(), 404);
    let ids: Vec<i64> = t.get("/api/guest/units/1001").await.json().await.unwrap();
    assert_eq!(ids, [20001, 20002, 20003]);
    let ids: Vec<i64> = t.get("/api/guest/units/1005").await.json().await.unwrap();
    assert_eq!(ids, [20004, 20005]);
}

#[tokio::test]
async fn main_numbers_stay_the_same_with_advanced_questions() {
    let t = spawn().await;
    let landing = t.with_cookie("").page("/").await;
    let sample = script_data(&landing, "sample-data");
    assert_eq!((sample["id"].as_i64().unwrap(), sample["subject"].as_str().unwrap()), (1, "Physics"));
    for words in ["148 questions", "1 full papers", "2022 to 2025"] {
        assert!(landing.contains(words), "{words}: {landing}");
    }
    let main: i64 = sqlx::query_scalar("SELECT count(*) FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id WHERE u.exam='main'")
        .fetch_one(&t.ctx.db)
        .await
        .unwrap();
    let advanced: i64 = sqlx::query_scalar("SELECT count(*) FROM bank.questions q JOIN bank.topics t ON t.id=q.topic_id JOIN bank.units u ON u.id=t.unit_id WHERE u.exam='advanced'")
        .fetch_one(&t.ctx.db)
        .await
        .unwrap();
    assert_eq!((main, advanced), (150, 5));

    let c = t.login("Asha").await;
    let builder = c.page("/papers/new").await;
    assert!(builder.contains(r#"name="units" value="1""#) && !builder.contains(r#"name="units" value="1001""#), "{builder}");
    assert!(builder.contains(r#"name="years" value="2025""#) && !builder.contains(r#"name="years" value="2016""#), "{builder}");
    let count = async |want: Value| -> i64 {
        c.post_json("/api/papers/count", want).await.json::<Value>().await.unwrap()["available"].as_i64().unwrap()
    };
    assert_eq!(count(json!({})).await, 148);
    assert_eq!(count(json!({ "units": [1001] })).await, 0);
    assert_eq!(count(json!({ "units": [1005] })).await, 0);
    assert_eq!(count(json!({ "years": [2016] })).await, 0);
    let r = c.build_raw(json!({ "count": 5, "units": [1001] })).await;
    assert_eq!(r.status(), 422);
    assert!(r.text().await.unwrap().contains("Only 0 questions match"));

    let page = c.page("/").await;
    assert!(page.contains("Where shall we start?") && !page.contains(r#"name="unit" value="1001""#), "{page}");
    assert_eq!(c.post_fields("/welcome", "class=12&unit=1001").await.status(), 422);
    assert_eq!(c.post_fields("/welcome", "class=12&unit=1").await.status(), 303);
    assert_eq!(c.me().await["next"]["unit_id"], 1);

    let guest = t.get("/api/guest/units/1").await.json::<Vec<i64>>().await.unwrap();
    assert_eq!(guest, (1..=25).collect::<Vec<_>>());
}
