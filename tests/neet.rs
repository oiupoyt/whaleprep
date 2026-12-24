mod common;

use std::collections::HashSet;

use common::exam::{item, script_data};
use common::papers::user;
use common::{TestApp, spawn};
use reqwest::Response;
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};
use whaleprep::App;
use whaleprep::time::Clock;

fn ist(at: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(&format!("{at}:00+05:30")).unwrap().timestamp_millis()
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

async fn guest_mark(t: &TestApp, qid: i64, value: &str) -> Response {
    t.post_json("/api/guest/mark", json!({ "qid": qid, "value": value })).await
}

#[tokio::test]
async fn neet_units_and_questions_are_in_the_bank() {
    let t = spawn().await;
    let units: Vec<(i64, String, String, String)> =
        sqlx::query_as("SELECT id, subject, name, exam FROM bank.units WHERE exam='neet' ORDER BY id").fetch_all(&t.ctx.db).await.unwrap();
    assert_eq!(
        units,
        [
            (2001, "Physics".into(), "Unit 1".into(), "neet".into()),
            (2101, "Biology".into(), "Biology Unit 1".into(), "neet".into()),
        ]
    );
    let rows: Vec<(i64, String, String, String, i64)> =
        sqlx::query_as("SELECT id, kind, source_label, solution, in_syllabus FROM bank.questions WHERE id BETWEEN 30001 AND 30006 ORDER BY id")
            .fetch_all(&t.ctx.db)
            .await
            .unwrap();
    assert_eq!(rows.len(), 6);
    assert!(rows.iter().all(|(_, kind, label, solution, in_syllabus)| kind == "MCQ" && label == "NEET 2021" && solution.is_empty() && *in_syllabus == 1));
    let ids: Vec<i64> = t.get("/api/guest/units/2001").await.json().await.unwrap();
    assert_eq!(ids, [30001, 30002, 30003]);
    let ids: Vec<i64> = t.get("/api/guest/units/2101").await.json().await.unwrap();
    assert_eq!(ids, [30004, 30005, 30006]);
    let body: Vec<Value> = t.get("/api/guest/questions?ids=30001,30004").await.json().await.unwrap();
    assert_eq!(body.len(), 2);
    assert_eq!(
        (body[0]["id"].as_i64(), body[0]["source"].as_str(), body[0]["subject"].as_str(), body[0]["kind"].as_str()),
        (Some(30001), Some("NEET 2021"), Some("Physics"), Some("mcq"))
    );
    assert_eq!(
        (body[1]["id"].as_i64(), body[1]["source"].as_str(), body[1]["subject"].as_str()),
        (Some(30004), Some("NEET 2021"), Some("Biology"))
    );
    for (qid, value, right, marks) in [(30001, "A", true, 4), (30001, "B", false, -1), (30004, "D", true, 4), (30004, "A", false, -1)] {
        let r = guest_mark(&t, qid, value).await;
        assert_eq!(r.status(), 200, "{qid} {value}");
        let body: Value = r.json().await.unwrap();
        assert_eq!(
            (&body["right"], &body["marks"], &body["unit_id"]),
            (&json!(right), &json!(marks), &json!(if qid == 30001 { 2001 } else { 2101 })),
            "{qid} {value}"
        );
    }
}

#[tokio::test]
async fn welcome_asks_for_the_track_and_refuses_the_other() {
    let (t, c) = user().await;
    let page = c.page("/").await;
    assert!(page.contains("What are you preparing for?"), "{page}");
    assert!(page.contains(r#"name="track" value="jee""#) && page.contains(r#"name="track" value="neet""#), "{page}");
    assert!(page.contains(r#"name="unit" value="1""#) && !page.contains(r#"name="unit" value="2001""#), "{page}");
    let page = c.page("/?track=neet").await;
    assert!(page.contains(r#"name="unit" value="1""#) && !page.contains(r#"name="unit" value="2001""#), "{page}");
    assert_eq!(c.post_fields("/welcome", "track=neet&class=12&unit=1").await.status(), 422);
    assert_eq!(c.post_fields("/welcome", "track=jee&class=12&unit=2001").await.status(), 422);
    assert_eq!(t.count("start_units").await, 0);

    let r = c.post_fields("/welcome", "track=neet&class=12&unit=2001").await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, "/"));
    let track: String = sqlx::query_scalar("SELECT track FROM users").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(track, "neet");
    let units: Vec<i64> = sqlx::query_scalar("SELECT unit_id FROM start_units ORDER BY unit_id").fetch_all(&t.ctx.db).await.unwrap();
    assert_eq!(units, [2001]);
    let data = voyage(&c.page("/").await);
    assert_eq!(data["exam"], "neet");
    assert_eq!(ids(&data), [2001, 2101]);
    assert_eq!(data["next"]["unit_id"], 2001);
    let data = voyage(&c.page("/?exam=advanced").await);
    assert_eq!((&data["exam"], ids(&data)), (&json!("neet"), vec![2001, 2101]));

    let other = t.login("Ravi").await;
    let page = other.post_fields("/welcome", "track=neet&class=12").await;
    assert_eq!(page.status(), 200);
    let page = page.text().await.unwrap();
    assert!(page.contains(r#"name="unit" value="2001""#) && page.contains(r#"name="unit" value="2101""#), "{page}");
    assert!(!page.contains(r#"name="unit" value="1""#), "{page}");
    let track: String = sqlx::query_scalar("SELECT track FROM users WHERE name='Ravi'").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(track, "neet");
    let class: Option<String> = sqlx::query_scalar("SELECT class FROM users WHERE name='Ravi'").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(class.as_deref(), Some("12"));
}

#[tokio::test]
async fn choosing_a_track_on_welcome_keeps_the_other_tracks_chapters() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    c.post_fields("/welcome", "track=neet&class=12&unit=2001").await;
    let units: Vec<i64> = sqlx::query_scalar("SELECT unit_id FROM start_units ORDER BY unit_id").fetch_all(&t.ctx.db).await.unwrap();
    assert_eq!(units, [1, 2001]);
    let track: String = sqlx::query_scalar("SELECT track FROM users").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(track, "neet");
}

#[tokio::test]
async fn you_page_switches_track_and_keeps_everything() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    let p = c.practise("unit=1").await;
    let q = c.session_ids(&p).await[0];
    c.answer(&p, q, &t.wrong(q).await).await;
    let before = (t.count("tries").await, t.count("retries").await, t.count("practice").await, t.count("start_units").await);
    let page = c.page("/you").await;
    assert!(page.contains("Your JEE and NEET progress are kept apart. Switching deletes nothing."), "{page}");
    assert!(page.contains(r#"action="/account/track""#) && page.contains(r#"name="track" value="neet""#), "{page}");
    let r = c.post_fields("/account/track", "track=neet").await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, "/you"));
    let track: String = sqlx::query_scalar("SELECT track FROM users").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(track, "neet");
    assert_eq!(c.me().await["track"], "neet");
    assert_eq!((t.count("tries").await, t.count("retries").await, t.count("practice").await, t.count("start_units").await), before);
    assert_eq!(c.post_fields("/account/track", "track=other").await.status(), 422);

    c.post_fields("/account/track", "track=jee").await;
    assert_eq!(c.me().await["track"], "jee");
    let data = voyage(&c.page("/").await);
    assert_eq!(data["exam"], "main");
    assert_eq!(data["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 1).unwrap()["tries"], 1);
    assert_eq!(c.me().await["due"], 0);
}

#[tokio::test]
async fn a_member_track_comes_from_the_account_not_the_address() {
    let (_t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    let page = c.page("/?track=neet").await;
    assert!(page.contains("Next stop: Unit 1") && !page.contains("Biology Unit 1"), "{page}");
    let data = voyage(&c.page("/?exam=neet").await);
    assert_eq!((&data["exam"], ids(&data)), (&json!("main"), vec![1, 2, 3, 4, 5, 6]));
    c.post_fields("/account/track", "track=neet").await;
    let data = voyage(&c.page("/?exam=advanced").await);
    assert_eq!((&data["exam"], ids(&data)), (&json!("neet"), vec![2001, 2101]));
}

#[tokio::test]
async fn neet_sessions_take_their_exam_from_the_unit() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "track=neet&class=12&unit=2001").await;
    let p = c.practise("unit=2001").await;
    let data = c.session(&p).await;
    assert_eq!((&data["exam"], &data["unit_id"], &data["map_url"]), (&json!("neet"), &json!(2001), &json!("/")));
    assert_eq!(question_ids(&data), HashSet::from([30001, 30002, 30003]));
    assert_eq!(data["questions"][0]["source"], "NEET 2021");
    assert_eq!(data["questions"][0]["subject"], "Physics");
    let p = c.practise("unit=2101").await;
    let data = c.session(&p).await;
    assert_eq!((&data["exam"], &data["unit_id"]), (&json!("neet"), &json!(2101)));
    assert_eq!(question_ids(&data), HashSet::from([30004, 30005, 30006]));
    assert_eq!(data["questions"][0]["subject"], "Biology");

    let p = c.practise("unit=2001").await;
    let reply = c.answer(&p, 30001, &t.wrong(30001).await).await;
    assert_eq!((&reply["right"], &reply["answer"]), (&json!(false), &json!("A")));
    let marks: i64 = sqlx::query_scalar("SELECT marks FROM tries WHERE qid=30001 ORDER BY id DESC LIMIT 1").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(marks, -1);
    let p = c.practise("unit=2001").await;
    let reply = c.answer(&p, 30002, &t.correct(30002).await).await;
    assert_eq!(reply["right"], true);
    let marks: i64 = sqlx::query_scalar("SELECT marks FROM tries WHERE qid=30002 ORDER BY id DESC LIMIT 1").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(marks, 4);

    t.next_day(1);
    let p = c.practise("source=retry").await;
    let data = c.session(&p).await;
    assert_eq!((&data["exam"], &data["map_url"]), (&json!("neet"), &json!("/")));
    assert_eq!(question_ids(&data), HashSet::from([30001]));
}

#[tokio::test]
async fn a_student_with_answers_in_both_tracks_keeps_every_number_apart() {
    let (t, c) = user().await;
    t.clock.set(ist("2026-12-23T12:00"));
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    let jee = c.sit("unit=1", 8).await;
    assert_eq!(jee.len(), 10);
    let jee_wrong: HashSet<i64> = jee[8..].iter().copied().collect();
    let main = voyage(&c.page("/").await);
    assert_eq!(main["exam"], "main");
    let island = main["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 1).unwrap();
    assert_eq!((&island["stage"], &island["accuracy"], &island["tries"]), (&json!(4), &json!(80), &json!(10)));
    assert_eq!(main["current"], 1);
    assert_eq!(c.me().await["week"]["done"], 1);

    c.post_fields("/account/track", "track=neet").await;
    let neet = c.sit("unit=2001", 2).await;
    assert_eq!(neet.len(), 3);
    let neet_wrong: HashSet<i64> = neet[2..].iter().copied().collect();
    let neet_map = voyage(&c.page("/").await);
    assert_eq!(neet_map["exam"], "neet");
    assert_eq!(ids(&neet_map), [2001, 2101]);
    let island = neet_map["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 2001).unwrap();
    assert_eq!((&island["stage"], &island["accuracy"], &island["tries"]), (&json!(3), &json!(66), &json!(3)));
    assert_eq!(neet_map["current"], 2001);
    assert_eq!(neet_map["next"]["unit_id"], 2001);
    assert_eq!(c.me().await["week"]["done"], 0);
    assert_eq!(c.me().await["next"]["unit_id"], 2001);

    c.post_fields("/account/track", "track=jee").await;
    let main = voyage(&c.page("/").await);
    let island = main["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 1).unwrap();
    assert_eq!((&island["stage"], &island["accuracy"], &island["tries"]), (&json!(4), &json!(80), &json!(10)));
    assert_eq!(main["current"], 1);
    assert_eq!(main["next"]["unit_id"], 2);
    assert_eq!(c.me().await["week"]["done"], 1);
    assert!(main["islands"].as_array().unwrap().iter().all(|i| i["unit_id"].as_i64().unwrap() <= 6));

    t.next_day(1);
    c.post_fields("/account/track", "track=neet").await;
    assert_eq!(c.due().await, 1);
    let page = c.page("/mistakes").await;
    assert!(page.contains("1 mistake to retry"), "{page}");
    let retry = c.practise("source=retry").await;
    assert_eq!(c.session_ids(&retry).await.into_iter().collect::<HashSet<_>>(), neet_wrong);
    let data = c.session(&retry).await;
    assert_eq!((&data["exam"], &data["map_url"]), (&json!("neet"), &json!("/")));
    c.post_fields("/account/track", "track=jee").await;
    assert_eq!(c.due().await, 2);
    let page = c.page("/mistakes").await;
    assert!(page.contains("2 mistakes to retry"), "{page}");
    let retry = c.practise("source=retry").await;
    assert_eq!(c.session_ids(&retry).await.into_iter().collect::<HashSet<_>>(), jee_wrong);

    c.post_fields("/account/track", "track=neet").await;
    t.tried("Asha", 2001, &[true; 10], t.clock.now()).await;
    assert_eq!(c.me().await["week"]["done"], 1);
    c.post_fields("/account/track", "track=jee").await;
    assert_eq!(c.me().await["week"]["done"], 1);
}

#[tokio::test]
async fn the_same_unit_twice_rule_stays_in_its_track() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    c.sit("unit=1", 10).await;
    t.clock.advance(60_000);
    c.sit("unit=1", 10).await;
    let main = voyage(&c.page("/").await);
    assert_ne!(main["next"]["unit_id"], 1, "unit 1 was done twice, so the next stop moves on");
    assert_eq!(main["next"]["unit_id"], 2);
    c.post_fields("/account/track", "track=neet").await;
    let neet = voyage(&c.page("/").await);
    assert_eq!(neet["next"]["unit_id"], 2001);
    c.sit("unit=2001", 3).await;
    t.clock.advance(60_000);
    c.sit("unit=2001", 3).await;
    let neet = voyage(&c.page("/").await);
    assert_ne!(neet["next"]["unit_id"], 2001, "unit 2001 was done twice, so the next stop moves on");
    assert_eq!(neet["next"]["unit_id"], 2101);
    c.post_fields("/account/track", "track=jee").await;
    let main = voyage(&c.page("/").await);
    assert_eq!(main["next"]["unit_id"], 2, "the NEET sessions did not disturb JEE");
}

#[tokio::test]
async fn a_session_or_result_opened_by_address_works_after_switching() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    let jee = c.practise("unit=1").await;
    let jee_q = c.session_ids(&jee).await[0];
    c.post_fields("/account/track", "track=neet").await;
    let data = c.session(&jee).await;
    assert_eq!((&data["exam"], &data["map_url"]), (&json!("main"), &json!("/")));
    assert_eq!(c.answer(&jee, jee_q, &t.correct(jee_q).await).await["right"], true);
    let neet = c.practise("unit=2001").await;
    let neet_q = c.session_ids(&neet).await[0];
    c.post_fields("/account/track", "track=jee").await;
    let data = c.session(&neet).await;
    assert_eq!((&data["exam"], &data["map_url"]), (&json!("neet"), &json!("/")));
    assert_eq!(c.answer(&neet, neet_q, &t.correct(neet_q).await).await["right"], true);
}

#[tokio::test]
async fn a_shared_jee_paper_can_be_sat_by_a_neet_student_and_counts_for_jee_only() {
    let (t, c) = user().await;
    t.clock.set(ist("2026-12-23T12:00"));
    let paper = c.build(json!({ "count": 10 })).await;
    let share = t.share_url(&paper).await;
    let neet = t.login("Ravi").await;
    neet.post_fields("/welcome", "track=neet&class=12&unit=2001").await;
    let page = neet.page(&share).await;
    assert!(page.contains("Take this paper"), "{page}");
    let attempt = neet.start(&paper).await;
    let data = neet.exam_data(&attempt).await;
    let qids: Vec<i64> = data["questions"].as_array().unwrap().iter().map(|q| q["id"].as_i64().unwrap()).collect();
    let mut items = Vec::new();
    for (n, qid) in qids.iter().enumerate() {
        let value = if n == 9 { t.wrong(*qid).await } else { t.correct(*qid).await };
        items.push(item(*qid, 1, &value));
    }
    assert_eq!(neet.send(&attempt, "submit", &items).await.status(), 200);
    assert_eq!(t.score(&attempt).await, 35);
    let result = neet.page(&format!("/result/{attempt}")).await;
    assert!(result.contains("Your result") && result.contains("<strong data-score>35</strong> of 40"), "{result}");
    assert!(!result.contains(r#"name="unit" value=""#), "a NEET student is not offered JEE chapters: {result}");

    let neet_map = voyage(&neet.page("/").await);
    assert_eq!(neet_map["exam"], "neet");
    assert_eq!(neet_map["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == 2001).unwrap()["tries"], 0);
    assert_eq!(neet.me().await["week"]["done"], 0);
    assert_eq!(neet.due().await, 0);
    t.next_day(1);
    assert_eq!(neet.due().await, 0, "the JEE mistake is not a NEET mistake");

    neet.post_fields("/account/track", "track=jee").await;
    let jee_map = voyage(&neet.page("/").await);
    assert_eq!(jee_map["exam"], "main");
    let tries: i64 = sqlx::query_scalar("SELECT count(*) FROM tries WHERE user_id=(SELECT id FROM users WHERE name='Ravi')").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(tries, 10);
    assert_eq!(jee_map["islands"].as_array().unwrap().iter().map(|i| i["tries"].as_i64().unwrap()).sum::<i64>(), 10);
    assert_eq!(neet.me().await["week"]["done"], 1);
    assert_eq!(neet.due().await, 1);
}

#[tokio::test]
async fn papers_and_builder_on_neet_show_one_page() {
    let (_t, c) = user().await;
    c.post_fields("/account/track", "track=neet").await;
    for path in ["/papers", "/papers/new"] {
        let page = c.page(path).await;
        assert!(page.contains("NEET papers are not here yet."), "{path}: {page}");
        assert!(page.contains(r#"href="/practice""#), "{path}: {page}");
        assert!(!page.contains("Make your own paper") && !page.contains("Real papers"), "{path}: {page}");
    }
    assert_eq!(c.post_json("/api/papers/count", json!({})).await.status(), 404);
    assert_eq!(c.build_raw(json!({ "count": 5 })).await.status(), 404);
    assert_eq!(c.post("/papers/real/1").await.status(), 404);

    let t2 = spawn().await;
    let page = t2.get("/guest/papers?exam=neet").await.text().await.unwrap();
    assert!(page.contains("NEET papers are not here yet."), "{page}");
    assert!(page.contains(r#"href="/guest/practice?exam=neet""#), "{page}");
}

#[tokio::test]
async fn guests_choose_neet_and_keep_it() {
    let t = spawn().await;
    let main = guest(&t.get("/guest").await.text().await.unwrap());
    assert_eq!((&main["exam"], unit_ids(&main)), (&json!("main"), vec![1, 2, 3, 4, 5, 6]));
    let neet = guest(&t.get("/guest?exam=neet").await.text().await.unwrap());
    assert_eq!((&neet["exam"], unit_ids(&neet)), (&json!("neet"), vec![2001, 2101]));
    let subjects: Vec<&str> = neet["units"].as_array().unwrap().iter().map(|u| u["subject"].as_str().unwrap()).collect();
    assert_eq!(subjects, ["Physics", "Biology"]);
    let start = t.get("/guest/practice?exam=neet").await.text().await.unwrap();
    let data = guest(&start);
    assert_eq!((&data["exam"], unit_ids(&data)), (&json!("neet"), vec![2001, 2101]));
    assert!(start.contains(r#"data-unit="2001""#) && start.contains(r#"data-unit="2101""#), "{start}");
    assert!(!start.contains(r#"data-unit="1""#) && !start.contains("Maths"), "{start}");
    let page = t.get("/guest/practice?exam=neet&unit=2001").await.text().await.unwrap();
    let data = guest(&page);
    assert_eq!((&data["exam"], &data["unit"], &data["retry"]), (&json!("neet"), &json!(2001), &json!(false)));
    assert_eq!((&data["map_url"], &data["again_url"]), (&json!("/guest?exam=neet"), &json!("/guest/practice?unit=2001&exam=neet")));
    assert_eq!(unit_ids(&data), [2001, 2101]);
    let data = guest(&t.get("/guest/practice?exam=neet&unit=2101").await.text().await.unwrap());
    assert_eq!(
        (&data["exam"], &data["unit"], &data["again_url"]),
        (&json!("neet"), &json!(2101), &json!("/guest/practice?unit=2101&exam=neet"))
    );
    let data = guest(&t.get("/guest/practice?unit=2001&exam=main").await.text().await.unwrap());
    assert_eq!((&data["exam"], &data["unit"]), (&json!("neet"), &json!(2001)), "the unit decides the exam");
    let data = guest(&t.get("/guest/practice?unit=1&exam=neet").await.text().await.unwrap());
    assert_eq!(
        (&data["exam"], &data["unit"], &data["map_url"], &data["again_url"]),
        (&json!("main"), &json!(1), &json!("/guest"), &json!("/guest/practice?unit=1"))
    );
    let data = guest(&t.get("/guest/practice?retry&exam=neet").await.text().await.unwrap());
    assert_eq!((&data["exam"], &data["unit"], &data["retry"]), (&json!("neet"), &Value::Null, &json!(true)));
    assert_eq!((&data["map_url"], &data["again_url"]), (&json!("/guest?exam=neet"), &Value::Null));
    assert_eq!(unit_ids(&data), [2001, 2101]);
    let ids: Vec<i64> = t.get("/api/guest/units/2001").await.json().await.unwrap();
    assert_eq!(ids, [30001, 30002, 30003]);
    let body: Vec<Value> = t.get("/api/guest/questions?ids=30001,30004").await.json().await.unwrap();
    assert_eq!(body.iter().map(|q| q["id"].as_i64().unwrap()).collect::<Vec<_>>(), [30001, 30004]);
    let r = t.post_json("/api/guest/mark", json!({ "qid": 30001, "value": "B" })).await;
    assert_eq!(r.status(), 200);
    let body: Value = r.json().await.unwrap();
    assert_eq!((&body["right"], &body["marks"], &body["unit_id"]), (&json!(false), &json!(-1), &json!(2001)));
}

#[tokio::test]
async fn units_of_the_other_track_are_refused() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    assert_eq!(c.post_fields("/practice", "unit=2001").await.status(), 404);
    assert_eq!(c.post_fields("/practice", "unit=2101").await.status(), 404);
    c.post_fields("/account/track", "track=neet").await;
    assert_eq!(c.post_fields("/practice", "unit=1").await.status(), 404);
    assert_eq!(c.post_fields("/practice", "unit=1001").await.status(), 404);
    assert_eq!(c.post_fields("/practice", "unit=2001").await.status(), 303);
    assert_eq!(t.count("practice").await, 1);
}

#[tokio::test]
async fn the_practice_page_lists_only_the_tracks_chapters() {
    let (_t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    let page = c.page("/practice").await;
    assert!(page.contains(r#"name="unit" value="1""#) && !page.contains(r#"name="unit" value="2001""#), "{page}");
    c.post_fields("/account/track", "track=neet").await;
    let page = c.page("/practice").await;
    assert!(page.contains(r#"name="unit" value="2001""#) && page.contains(r#"name="unit" value="2101""#), "{page}");
    assert!(!page.contains(r#"name="unit" value="1""#) && !page.contains("Maths"), "{page}");
    let page = c.page("/practice?exam=advanced").await;
    assert!(page.contains(r#"name="unit" value="2001""#) && !page.contains(r#"name="unit" value="1001""#), "{page}");
}

#[tokio::test]
async fn unseen_questions_ignore_the_other_track() {
    let (t, c) = user().await;
    c.post_fields("/welcome", "track=jee&class=12&unit=1").await;
    let p = c.practise("unit=1").await;
    let q = c.session_ids(&p).await[0];
    c.answer(&p, q, &t.correct(q).await).await;
    assert_eq!(c.available(json!({ "unseen_only": true })).await, 147);
    c.post_fields("/account/track", "track=neet").await;
    c.sit("unit=2001", 0).await;
    c.post_fields("/account/track", "track=jee").await;
    assert_eq!(c.available(json!({ "unseen_only": true })).await, 147);
    assert_eq!(c.available(json!({})).await, 148);
}

#[tokio::test]
async fn the_track_migration_keeps_existing_accounts_on_jee() {
    let dir = common::TempDir::new();
    common::make_bank(&dir.path().join("bank.db")).await;
    let cfg = common::config(dir.path(), "127.0.0.1:1");
    {
        let mut conn = SqliteConnectOptions::new().filename(&cfg.app_db).create_if_missing(true).connect().await.unwrap();
        let all = sqlx::migrate!();
        let old = sqlx::migrate::Migrator::with_migrations(all.migrations.iter().filter(|m| m.version <= 4).cloned().collect());
        old.run(&mut conn).await.unwrap();
        for sql in [
            "INSERT INTO users(id,name,created_at) VALUES('u','Asha',0)",
            "INSERT INTO start_units(user_id,unit_id) VALUES('u',1)",
            "INSERT INTO practice(id,user_id,source,qids,created_at) VALUES('p','u','unit:1','[1]',0)",
            "INSERT INTO tries(user_id,qid,unit_id,value,is_right,marks,ms,at,practice_id) VALUES('u',1,1,'A',1,4,0,0,'p')",
            "INSERT INTO retries(user_id,qid,due_day,last_day) VALUES('u',1,1,0)",
        ] {
            sqlx::query(sql).execute(&mut conn).await.unwrap();
        }
        conn.close().await.unwrap();
    }
    let app = App::open(cfg, Clock::default()).await.unwrap();
    let track: String = sqlx::query_scalar("SELECT track FROM users WHERE id='u'").fetch_one(&app.db).await.unwrap();
    assert_eq!(track, "jee");
    for table in ["start_units", "practice", "tries", "retries"] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}"))).fetch_one(&app.db).await.unwrap();
        assert_eq!(n, 1, "{table}");
    }
}
