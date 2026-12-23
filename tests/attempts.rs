mod common;

use common::exam::{RULES, exam, item};
use serde_json::{Value, json};
use whaleprep::attempts::close_overdue;
use whaleprep::bank::Kind;
use whaleprep::marking::{Given, Outcome, Rules, mark};

const HOUR: i64 = 3_600_000;
const MAX_FIVE: &str = r#"{"right":4,"wrong":-1,"num_wrong":-1,"num_max":5}"#;
/// Physics: ten numericals across units 1 and 2.
const NUMERICALS: [i64; 10] = [21, 22, 23, 24, 25, 46, 47, 48, 49, 50];

#[tokio::test]
async fn starting_twice_gives_the_open_attempt() {
    let (t, c, a, _) = exam().await;
    let paper: String = sqlx::query_scalar("SELECT paper_id FROM attempts").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(c.start(&paper).await, a);
    let (one, two) = tokio::join!(t.login("Ravi"), t.login("Ravi"));
    let (one, two) = tokio::join!(one.start(&paper), two.start(&paper));
    assert_eq!(one, two, "a double click");
    assert_eq!(t.count("attempts").await, 2);
    c.submit(&a).await;
    assert_ne!(c.start(&paper).await, a, "a closed paper can be taken again");
}

#[tokio::test]
async fn an_overdue_attempt_is_not_reopened() {
    let (t, c, a, _) = exam().await;
    let paper: String = sqlx::query_scalar("SELECT paper_id FROM attempts").fetch_one(&t.ctx.db).await.unwrap();
    t.clock.advance(4 * HOUR);
    assert_ne!(c.start(&paper).await, a);
    assert!(t.submitted_at(&a).await.is_some());
}

#[tokio::test]
async fn thirty_papers_can_be_started_in_a_day() {
    let t = common::spawn().await;
    let (c, friend) = (t.login("Asha").await, t.login("Friend").await);
    let paper = t.paper(RULES, &[1, 2]).await;
    let mut last = String::new();
    for _ in 0..30 {
        last = c.start(&paper).await;
        c.submit(&last).await;
        t.clock.advance(60_000);
    }
    let refused = c.post(&format!("/papers/{paper}/start")).await;
    assert_eq!(refused.status(), 429);
    assert!(refused.text().await.unwrap().contains("You have started a lot of papers today. Try again tomorrow."));
    assert_eq!(c.post("/papers/real/1").await.status(), 429);
    assert_eq!(t.count("attempts").await, 30);
    friend.start(&paper).await;

    // The first of them was started 30 minutes ago.
    t.clock.advance(24 * HOUR - 30 * 60_000 + 1);
    let open = c.start(&paper).await;
    assert_ne!(open, last);
    assert_eq!(c.post("/papers/real/1").await.status(), 429, "the other 29 still count");
    assert_eq!(c.start(&paper).await, open, "a paper that is open can always be continued");
}

/// The exam page keeps a refused answer on the device and sends it again.
#[tokio::test]
async fn a_flood_of_saves_is_slowed_and_loses_nothing() {
    let (t, c, a, q) = exam().await;
    t.clock.set(t.deadline(&a).await - 10 * 60_000);
    let friend = t.login("Friend").await;
    let mut seq = 0;
    let refused = loop {
        seq += 1;
        let r = c.send(&a, "answers", &[item(q, seq, "B")]).await;
        if r.status() != 200 || seq == 130 {
            break r;
        }
    };
    assert_eq!((refused.status().as_u16(), seq), (429, 121));
    assert_eq!(refused.json::<Value>().await.unwrap()["code"], "too_many");
    assert_eq!(c.exam_data(&a).await["answers"]["1"]["seq"], 120, "pages still open, and the last accepted answer is there");
    assert_eq!(c.submit(&a).await.status(), 429);
    assert_eq!(friend.post_json("/api/theme", json!({ "theme": "dark" })).await.status(), 200, "others are not slowed");
    t.clock.advance(3_000);
    assert_eq!(c.send(&a, "submit", &[item(q, 121, "A")]).await.status(), 200, "by the page's next try it goes through");
    assert_eq!(t.score(&a).await, 4);
}

#[tokio::test]
async fn an_unknown_paper_is_not_found() {
    let t = common::spawn().await;
    assert_eq!(t.login("Asha").await.post("/papers/nope/start").await.status(), 404);
    assert_eq!(t.post_form("/papers/nope/start", &[]).await.headers()["location"], "/sign-in");
}

#[tokio::test]
async fn the_page_has_what_the_screen_needs_and_no_answers() {
    let (t, c, a, _) = exam().await;
    c.save(&a, 1, 7, "C").await;
    let r = c.get(&format!("/exam/{a}")).await;
    assert_eq!(r.headers()["cache-control"], "no-store");
    let page = r.text().await.unwrap();
    assert!(!page.contains("FIXTURE-SOLUTION") && !page.contains("<p>Question"), "bank HTML must not sit raw in the script block");
    assert!(page.contains("Fixture &#60;paper&#62;"), "{page}");

    let data = c.exam_data(&a).await;
    let mut keys: Vec<_> = data.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["answers", "attempt", "deadline_at", "now", "num_max", "questions"]);
    assert_eq!((&data["attempt"], &data["num_max"]), (&json!(a), &Value::Null));
    let first = &data["questions"][0];
    assert_eq!(
        first,
        &json!({
            "id": 1, "subject": "Physics", "kind": "mcq", "scored": true, "stem": "<p>Question 1: \\(x_{0}\\)</p>",
            "options": ["Option A of 1", "Option B of 1", "Option C of 1", "Option D of 1"],
        })
    );
    let last = &data["questions"][74];
    assert_eq!((&last["id"], &last["kind"], &last["scored"], &last["options"]), (&json!(125), &json!("num"), &json!(false), &json!([])));
    assert_eq!(data["questions"].as_array().unwrap().len(), 75);
    assert_eq!(data["answers"]["1"], json!({ "value": "C", "marked": false, "ms": 1000, "seq": 7 }));
    assert_eq!(data["answers"]["2"], json!({ "value": "", "marked": false, "ms": 0, "seq": 0 }));
    assert_eq!(data["deadline_at"].as_i64().unwrap(), t.deadline(&a).await);
}

#[tokio::test]
async fn later_seq_wins_across_tabs() {
    let (t, c, a, q) = exam().await;
    c.save(&a, q, 5, "C").await;
    let r = c.save(&a, q, 3, "A").await;
    assert_eq!(r["saved"], json!([{ "qid": q, "seq": 5 }]));
    assert_eq!(t.value(&a, q).await, "C");
    assert_eq!(r["deadline_at"].as_i64().unwrap(), t.deadline(&a).await);
    assert!((r["now"].as_i64().unwrap() - t.clock.now()).abs() < 5_000);
}

#[tokio::test]
async fn an_empty_save_reports_the_time() {
    let (_, c, a, _) = exam().await;
    let r = c.send(&a, "answers", &[]).await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.json::<Value>().await.unwrap()["saved"], json!([]));
}

/// The exam can be open on two devices. The one that wakes up asks, and takes what is newer.
#[tokio::test]
async fn an_empty_save_brings_back_the_stored_answers() {
    let (_, c, a, _) = exam().await;
    let ask = async || c.send(&a, "answers", &[]).await.json::<Value>().await.unwrap()["answers"].clone();
    assert_eq!(ask().await, json!([]));
    c.save(&a, 21, 4, "2.5").await;
    c.send(&a, "answers", &[json!({ "qid": 1, "seq": 9, "value": "", "marked": true, "ms": 70 })]).await;
    assert_eq!(
        ask().await,
        json!([{ "qid": 1, "seq": 9, "value": "", "marked": true, "ms": 70 }, { "qid": 21, "seq": 4, "value": "2.5", "marked": false, "ms": 1000 }])
    );
    assert!(c.save(&a, 1, 10, "A").await.get("answers").is_none(), "a normal save stays small");
}

#[tokio::test]
async fn reload_keeps_the_deadline() {
    let (t, c, a, _) = exam().await;
    let d = c.deadline(&a).await;
    t.clock.advance(600_000);
    assert_eq!(c.deadline(&a).await, d);
}

#[tokio::test]
async fn late_answers_get_thirty_seconds() {
    let (t, c, a, q) = exam().await;
    t.clock.set(t.deadline(&a).await + 29_000);
    assert_eq!(c.save_status(&a, q, 1, "B").await, 200);
    t.clock.advance(2_000);
    let r = c.send(&a, "answers", &[item(q, 2, "C")]).await;
    assert_eq!(r.status(), 409);
    let body: Value = r.json().await.unwrap();
    assert_eq!((&body["code"], &body["result_url"]), (&json!("closed"), &json!(format!("/result/{a}"))));
    assert_eq!(t.value(&a, q).await, "B");
    assert_eq!(t.submitted_at(&a).await, Some(t.deadline(&a).await), "the refused save closed it, as of the deadline");
}

#[tokio::test]
async fn closed_attempt_cannot_change() {
    let (t, c, a, q) = exam().await;
    c.save(&a, 2, 1, "A").await;
    c.save(&a, 3, 1, "C").await;
    let r = c.submit(&a).await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.json::<Value>().await.unwrap(), json!({ "result_url": format!("/result/{a}") }));
    let s = t.score(&a).await;
    assert_eq!(s, 3, "one right, one wrong");
    assert_eq!(c.save_status(&a, q, 99, &t.correct(q).await).await, 409);
    assert_eq!(t.score(&a).await, s);
    assert_eq!(c.submit(&a).await.status(), 200, "submitting again is safe");
    assert_eq!((t.count("tries").await, t.answered(&a).await), (2, 2));
    let r = c.get(&format!("/exam/{a}")).await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, format!("/result/{a}").as_str()));
}

/// The screen tells the student about answers that came too late, so they must not look accepted.
#[tokio::test]
async fn submitting_again_admits_to_answers_it_did_not_take() {
    let (t, c, a, q) = exam().await;
    c.save(&a, q, 5, "A").await;
    c.submit(&a).await;
    assert_eq!(c.send(&a, "submit", &[item(q, 5, "A")]).await.status(), 200);
    assert_eq!(c.send(&a, "submit", &[item(q, 6, "B")]).await.status(), 409);
    assert_eq!(t.value(&a, q).await, "A");
}

#[tokio::test]
async fn submit_stores_what_it_carries() {
    let (t, c, a, q) = exam().await;
    assert_eq!(c.send(&a, "submit", &[item(q, 1, &t.correct(q).await), item(2, 1, "A")]).await.status(), 200);
    assert_eq!(t.score(&a).await, 3);
}

#[tokio::test]
async fn abandoned_attempt_closes_itself() {
    let (t, c, a, q) = exam().await;
    c.save(&a, q, 1, &t.correct(q).await).await;
    assert_eq!(close_overdue(&t.ctx).await.unwrap(), 0);
    t.clock.advance(4 * HOUR);
    assert_eq!(close_overdue(&t.ctx).await.unwrap(), 1);
    assert_eq!(close_overdue(&t.ctx).await.unwrap(), 0);
    assert_eq!((t.score(&a).await, t.max_score(&a).await), (4, 73 * 4));
    assert_eq!(t.submitted_at(&a).await, Some(t.deadline(&a).await));
}

#[tokio::test]
async fn opening_an_overdue_exam_closes_it() {
    let (t, c, a, _) = exam().await;
    t.clock.advance(4 * HOUR);
    assert_eq!(c.get(&format!("/exam/{a}")).await.headers()["location"], format!("/result/{a}"));
    assert!(t.submitted_at(&a).await.is_some());
}

#[tokio::test]
async fn one_broken_attempt_does_not_keep_others_open() {
    let (t, c, a, _) = exam().await;
    let paper = t.paper(RULES, &[1, 2]).await;
    let broken = c.start(&paper).await;
    sqlx::query("UPDATE papers SET rules='unreadable' WHERE id=?").bind(&paper).execute(&t.ctx.db).await.unwrap();
    sqlx::query("UPDATE attempts SET deadline_at=deadline_at-1000 WHERE id=?").bind(&broken).execute(&t.ctx.db).await.unwrap();
    t.clock.advance(4 * HOUR);
    assert!(close_overdue(&t.ctx).await.is_err(), "the failure is reported");
    assert!(t.submitted_at(&a).await.is_some());
    assert!(t.submitted_at(&broken).await.is_none());
}

/// A new bank may have dropped a question that an open paper holds.
#[tokio::test]
async fn a_question_gone_from_the_bank_does_not_stop_the_paper() {
    let (t, c, a, _) = exam().await;
    c.save(&a, 1, 1, "A").await;
    c.save(&a, 2, 1, "B").await;
    t.edit_bank("DELETE FROM questions WHERE id=2").await;

    let data = c.exam_data(&a).await;
    let gone = &data["questions"][1];
    assert_eq!((&gone["id"], &gone["subject"], &gone["scored"], &gone["options"]), (&json!(2), &json!("Physics"), &json!(false), &json!([])));
    assert!(gone["stem"].as_str().unwrap().contains("no longer available"), "{gone}");
    assert_eq!((data["questions"].as_array().unwrap().len(), &data["answers"]["2"]["value"]), (75, &json!("B")));

    let r = c.send(&a, "answers", &[item(2, 2, "C"), item(3, 1, "C")]).await;
    assert_eq!(r.status(), 200, "an answer kept on the device must not hold up the others");
    assert_eq!(r.json::<Value>().await.unwrap()["saved"], json!([{ "qid": 2, "seq": 2 }, { "qid": 3, "seq": 1 }]));
    assert_eq!(c.save_status(&a, 2, 3, "nonsense").await, 422);

    assert_eq!(c.send(&a, "submit", &[item(1, 1, "A"), item(2, 2, "C")]).await.status(), 200);
    assert_eq!((t.score(&a).await, t.max_score(&a).await), (8, 72 * 4));
    assert_eq!((t.count("tries").await, t.retries().await), (2, vec![]));
    let paper = t.paper_of(&a).await;
    let shared = c.page(&t.share_url(&paper).await).await;
    assert!(shared.contains("75 questions") && shared.contains("3 questions are not marked"), "{shared}");
}

#[tokio::test]
async fn a_paper_that_begins_with_a_lost_question_still_opens() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    let a = c.start(&t.paper(MAX_FIVE, &[9998, 26, 9999]).await).await;
    let data = c.exam_data(&a).await;
    let subjects: Vec<_> = data["questions"].as_array().unwrap().iter().map(|q| q["subject"].clone()).collect();
    assert_eq!(subjects, ["Physics"; 3], "a lost question sits with its neighbours");
    t.clock.advance(4 * HOUR);
    assert_eq!(close_overdue(&t.ctx).await.unwrap(), 1);
    assert_eq!(t.max_score(&a).await, 4);
}

/// Then the bank itself is wrong, and marking would close every open paper at nothing.
#[tokio::test]
async fn a_bank_with_none_of_the_questions_does_not_close_papers() {
    let (t, c, a, q) = exam().await;
    c.save(&a, q, 1, "A").await;
    t.edit_bank("UPDATE questions SET id=id+1000").await;
    assert_eq!(c.submit(&a).await.status(), 500);
    t.clock.advance(4 * HOUR);
    assert!(close_overdue(&t.ctx).await.is_err());
    assert!(t.submitted_at(&a).await.is_none());
    t.edit_bank("UPDATE questions SET id=id-1000").await;
    assert_eq!(close_overdue(&t.ctx).await.unwrap(), 1);
    assert_eq!(t.score(&a).await, 4);
}

#[tokio::test]
async fn five_numericals_count_in_each_subject() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    let fifteen = [21, 22, 23, 24, 25, 71, 72, 73, 74, 75, 121, 122, 123, 124, 146];
    let a = c.start(&t.paper(MAX_FIVE, &fifteen).await).await;
    for q in fifteen {
        assert_eq!(c.save_status(&a, q, 1, &t.correct(q).await).await, 200, "{q}");
    }
    c.submit(&a).await;
    assert_eq!((t.score(&a).await, t.max_score(&a).await), (60, 60));
}

#[tokio::test]
async fn a_submit_after_the_grace_period_stores_nothing() {
    let (t, c, a, q) = exam().await;
    t.clock.set(t.deadline(&a).await + 30_000);
    assert_eq!(c.save_status(&a, 2, 1, "B").await, 200, "the last moment still counts");
    t.clock.advance(1);
    assert_eq!(c.send(&a, "submit", &[item(q, 1, "A")]).await.status(), 409);
    assert_eq!((t.value(&a, q).await.as_str(), t.score(&a).await), ("", 4));
}

/// A phone that slept past the deadline finds out from the save it sends on waking.
#[tokio::test]
async fn an_empty_save_on_an_overdue_paper_says_it_is_closed() {
    let (t, c, a, _) = exam().await;
    t.clock.set(t.deadline(&a).await + 30_001);
    let r = c.send(&a, "answers", &[]).await;
    assert_eq!(r.status(), 409);
    assert_eq!(r.json::<Value>().await.unwrap()["result_url"], format!("/result/{a}"));
    assert!(t.submitted_at(&a).await.is_some());
}

#[tokio::test]
async fn a_mistake_is_due_the_day_after_the_deadline_however_late_it_is_marked() {
    let (t, c, a, q) = exam().await;
    c.save(&a, q, 1, "B").await;
    let deadline = t.deadline(&a).await;
    t.clock.set(deadline + 5 * 24 * HOUR);
    close_overdue(&t.ctx).await.unwrap();
    let due: i64 = sqlx::query_scalar("SELECT due_day FROM retries").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(due, whaleprep::time::ist_day(deadline) + 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn racing_closers_close_once() {
    let (t, c, first, q) = exam().await;
    c.submit(&first).await;
    let paper: String = sqlx::query_scalar("SELECT paper_id FROM attempts").fetch_one(&t.ctx.db).await.unwrap();
    for round in 1..=15 {
        let a = c.start(&paper).await;
        c.save(&a, q, 1, "B").await;
        t.clock.set(t.deadline(&a).await + 31_000);
        let (s1, n1, s2, n2, r) = tokio::join!(
            c.submit(&a),
            async { tokio::spawn({ let ctx = t.ctx.clone(); async move { close_overdue(&ctx).await } }).await.unwrap() },
            c.submit(&a),
            async { tokio::spawn({ let ctx = t.ctx.clone(); async move { close_overdue(&ctx).await } }).await.unwrap() },
            async { c.get(&format!("/exam/{a}")).await.status().as_u16() },
        );
        assert_eq!((s1.status().as_u16(), s2.status().as_u16(), r), (200, 200, 303));
        assert!(n1.unwrap() + n2.unwrap() <= 1);
        assert_eq!((t.count("tries").await, t.score(&a).await), (round, -1), "round {round}");
    }
}

/// SQLite gives up on its lock after five seconds. When a whole class submits together the last one
/// waits longer than that, and must not be told that it failed.
#[tokio::test]
async fn a_submit_waits_its_turn_however_long_the_queue() {
    let (t, c, a, q) = exam().await;
    let slow = t.ctx.write().await.unwrap();
    let ahead = async {
        tokio::time::sleep(std::time::Duration::from_secs(6)).await;
        slow.commit().await.unwrap();
    };
    let items = [item(q, 1, "A")];
    let ((), submitted, signed_in) = tokio::join!(ahead, c.send(&a, "submit", &items), t.login("Ravi"));
    assert_eq!(submitted.status(), 200);
    assert_eq!((t.score(&a).await, signed_in.me().await["name"].clone()), (4, json!("Ravi")));
}

/// Submitting on time and the last save at once: either the save counts or it is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_save_racing_submit_is_counted_or_refused() {
    let (t, c, first, q) = exam().await;
    c.submit(&first).await;
    let paper: String = sqlx::query_scalar("SELECT paper_id FROM attempts").fetch_one(&t.ctx.db).await.unwrap();
    for _ in 0..15 {
        let a = c.start(&paper).await;
        let (saved, submitted) = tokio::join!(c.save_status(&a, q, 1, "A"), c.submit(&a));
        assert_eq!(submitted.status(), 200);
        assert_eq!(t.score(&a).await, if saved == 200 { 4 } else { 0 }, "save said {saved}");
    }
}

#[tokio::test]
async fn someone_elses_attempt_is_not_found() {
    let (t, _, a, q) = exam().await;
    let m = t.login("Mallory").await;
    assert_eq!(m.save_status(&a, q, 1, "A").await, 404);
    assert_eq!(m.submit(&a).await.status(), 404);
    assert_eq!(m.get(&format!("/exam/{a}")).await.status(), 404);
    assert!(t.submitted_at(&a).await.is_none());
    let stranger = t.with_cookie("");
    assert_eq!(stranger.save_status(&a, q, 1, "A").await, 401);
    assert_eq!(stranger.get(&format!("/exam/{a}")).await.headers()["location"], format!("/sign-in?next=%2Fexam%2F{a}"));
}

#[tokio::test]
async fn impossible_answers_are_refused() {
    let (t, c, a, _) = exam().await;
    for (qid, value) in [(1, "E"), (1, "a"), (1, "AB"), (1, "2"), (21, "A"), (21, "1e5"), (21, "inf"), (21, "1.2.3"), (21, "-"), (21, "."), (21, "1."), (21, "+1"), (21, " 1"), (21, "123456789012345678901"), (26, "A")] {
        assert_eq!(c.save_status(&a, qid, 1, value).await, 422, "{qid} {value}");
    }
    for (qid, value) in [(1, "A"), (1, ""), (21, "-12.50"), (21, ".5"), (21, "-.5"), (21, "007"), (21, "12345678901234567890"), (21, "")] {
        assert_eq!(c.save_status(&a, qid, t.clock.now(), value).await, 200, "{qid} {value}");
    }
    let r = c.send(&a, "answers", &[item(2, 1, "B"), item(1, 1, "E")]).await;
    assert_eq!(r.status(), 422);
    assert_eq!(t.value(&a, 2).await, "", "a refused batch stores nothing");
    let r = c.post_json(&format!("/api/attempts/{a}/answers"), json!({ "items": [{ "qid": "x" }] })).await;
    assert_eq!((r.status().as_u16(), r.json::<Value>().await.unwrap()["code"].clone()), (422, json!("bad_input")));
}

#[tokio::test]
async fn time_spent_only_grows_and_is_bounded() {
    let (t, c, a, _) = exam().await;
    let ms = async || -> i64 { sqlx::query_scalar("SELECT ms FROM answers WHERE attempt_id=? AND qid=1").bind(&a).fetch_one(&t.ctx.db).await.unwrap() };
    let send = async |seq: i64, ms: i64| c.send(&a, "answers", &[json!({ "qid": 1, "seq": seq, "value": "A", "marked": true, "ms": ms })]).await.status();
    assert_eq!(send(1, 5_000).await, 200);
    assert_eq!(send(2, 3_000).await, 200);
    assert_eq!(ms().await, 5_000);
    assert_eq!(send(3, -9).await, 200);
    assert_eq!(send(4, i64::MAX).await, 200);
    assert_eq!(ms().await, 180 * 60_000);
    assert_eq!(c.exam_data(&a).await["answers"]["1"]["marked"], true);
}

/// The page keeps the newest, but nothing stops a batch from naming a question twice.
#[tokio::test]
async fn the_newest_of_two_answers_in_one_save_counts() {
    let (t, c, a, q) = exam().await;
    let r = c.send(&a, "answers", &[item(q, 5, "B"), item(q, 7, "C"), item(q, 6, "D"), item(2, 1, "")]).await;
    assert_eq!(r.json::<Value>().await.unwrap()["saved"], json!([{ "qid": q, "seq": 5 }, { "qid": q, "seq": 7 }, { "qid": q, "seq": 7 }, { "qid": 2, "seq": 1 }]));
    assert_eq!(t.value(&a, q).await, "C");
    // Text such as 1.50 must come back as it was typed.
    c.save(&a, 21, 1, "1.50").await;
    assert_eq!(t.value(&a, 21).await, "1.50");
}

#[tokio::test]
async fn a_sixth_numerical_is_refused() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    let a = c.start(&t.paper(MAX_FIVE, &NUMERICALS).await).await;
    let five: Vec<_> = NUMERICALS[..5].iter().map(|q| item(*q, 1, "1")).collect();
    assert_eq!(c.send(&a, "answers", &five).await.status(), 200);
    let r = c.send(&a, "answers", &[item(46, 1, "1")]).await;
    assert_eq!(r.status(), 422);
    assert_eq!(r.json::<Value>().await.unwrap()["error"], "You have answered 5. Clear one first.");
    assert_eq!(t.value(&a, 46).await, "");
    assert_eq!(c.save_status(&a, 21, 2, "2").await, 200, "changing one of the five");
    let swap = [item(46, 1, "1"), item(21, 3, "")];
    assert_eq!(c.send(&a, "answers", &swap).await.status(), 200, "swapping in one save");
    assert_eq!(c.exam_data(&a).await["num_max"], 5);
}

/// An unmarked numerical cannot earn anything, so it must not use up one of the five.
#[tokio::test]
async fn unmarked_numericals_do_not_use_a_place() {
    let t = common::spawn().await;
    let c = t.login("Asha").await;
    let maths = [125, 121, 122, 123, 124, 146];
    let a = c.start(&t.paper(MAX_FIVE, &maths).await).await;
    for q in maths {
        let value = if q == 125 { "7".into() } else { t.correct(q).await };
        assert_eq!(c.save_status(&a, q, 1, &value).await, 200, "{q}");
    }
    c.submit(&a).await;
    assert_eq!((t.score(&a).await, t.max_score(&a).await), (20, 20));
}

#[tokio::test]
async fn unverified_questions_are_not_marked_or_retried() {
    let (t, c, a, _) = exam().await;
    c.save(&a, 120, 1, "A").await;
    c.save(&a, 125, 1, "7").await;
    c.save(&a, 1, 1, "B").await;
    c.submit(&a).await;
    assert_eq!((t.score(&a).await, t.max_score(&a).await), (-1, 73 * 4));
    assert_eq!((t.count("tries").await, t.retries().await), (1, vec![1]));
    let counts: (i64, i64) = sqlx::query_as("SELECT right_n, wrong_n FROM attempts").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(counts, (0, 1));
}

#[tokio::test]
async fn tries_hold_what_was_answered() {
    let (t, c, a, _) = exam().await;
    c.save(&a, 1, 1, "A").await;
    c.save(&a, 21, 1, "3").await;
    c.submit(&a).await;
    let rows: Vec<(i64, i64, String, i64, i64, i64, String)> =
        sqlx::query_as("SELECT qid,unit_id,value,is_right,marks,ms,attempt_id FROM tries ORDER BY qid").fetch_all(&t.ctx.db).await.unwrap();
    assert_eq!(rows, [(1, 1, "A".into(), 1, 4, 1000, a.clone()), (21, 1, "3".into(), 0, -1, 1000, a.clone())]);
    assert_eq!(t.retries().await, [21]);
}

fn numericals(subject: &'static str, values: &[&'static str]) -> Vec<Given<'static>> {
    values.iter().map(|value| Given { subject, kind: Kind::Num, answer: Some("2"), value }).collect()
}

#[test]
fn only_first_five_numericals_count() {
    let r = Rules { right: 4, wrong: -1, num_wrong: -1, num_max: Some(5) };
    let v: Vec<Given> = (0..10).map(|i| Given { subject: "Physics", kind: Kind::Num, answer: Some("2"), value: if i < 6 { "2" } else { "" } }).collect();
    let (_, score, max) = mark(&r, &v);
    assert_eq!((score, max), (20, 20));
}

#[test]
fn the_first_five_are_the_answered_ones_in_each_subject() {
    let r = Rules { right: 4, wrong: -1, num_wrong: -1, num_max: Some(5) };
    let mut v = numericals("Physics", &["", "2", "", "3", "2", "2", "2", "2", ""]);
    v.extend(numericals("Maths", &["2", "2"]));
    let (o, score, max) = mark(&r, &v);
    assert_eq!((score, max), (4 * 4 - 1 + 8, 20 + 8));
    assert!(matches!(o[7], (Outcome::NotMarked, 0)), "the sixth answered");
    assert!(matches!(o[8], (Outcome::Blank, 0)));
}

#[test]
fn wrong_answers_cost_what_the_rules_say() {
    let r = Rules { right: 4, wrong: -1, num_wrong: 0, num_max: None };
    let given = |kind, value| Given { subject: "Physics", kind, answer: Some(if kind == Kind::Num { "2" } else { "A" }), value };
    let (o, score, max) = mark(&r, &[given(Kind::Mcq, "B"), given(Kind::Num, "3"), given(Kind::Mcq, "A"), given(Kind::Mcq, "")]);
    assert!(matches!(o[..], [(Outcome::Wrong, -1), (Outcome::Wrong, 0), (Outcome::Right, 4), (Outcome::Blank, 0)]));
    assert_eq!((score, max), (3, 16));
}

#[test]
fn unverified_answer_is_not_marked() {
    let r = Rules { right: 4, wrong: -1, num_wrong: 0, num_max: None };
    let (o, score, max) = mark(&r, &[Given { subject: "Maths", kind: Kind::Num, answer: None, value: "7" }, Given { subject: "Maths", kind: Kind::Mcq, answer: None, value: "A" }]);
    assert!(o.iter().all(|o| matches!(o, (Outcome::NotMarked, 0))));
    assert_eq!((score, max), (0, 0));
}
