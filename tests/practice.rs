mod common;

use std::collections::HashSet;

use common::exam::script_data;
use common::learn::{practice, wrong_answer};
use common::papers::user;
use serde_json::{Value, json};

const DAY: i64 = 86_400_000;

/// Milliseconds at a time in India.
fn ist(at: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(&format!("{at}:00+05:30")).unwrap().timestamp_millis()
}

// Sessions

#[tokio::test]
async fn a_session_has_ten_usable_questions_from_the_unit() {
    let (t, c) = user().await;
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE id BETWEEN 101 AND 109").await;
    let p = c.practise("unit=5").await;
    let ids: HashSet<i64> = c.session_ids(&p).await.into_iter().collect();
    assert_eq!(ids.len(), 10);
    assert!(ids.iter().all(|q| (110..=125).contains(q) && ![120, 125].contains(q)), "{ids:?}");
    let data = c.session(&p).await;
    assert_eq!((&data["id"], &data["unit_id"], &data["answers"]), (&json!(p), &json!(5), &json!({})));
    let q = &data["questions"][0];
    assert_eq!((&q["subject"], &q["unit"]), (&json!("Maths"), &json!("Unit 5")));
    let mut keys: Vec<_> = q.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["id", "kind", "options", "source", "stem", "subject", "unit"]);
}

#[tokio::test]
async fn questions_not_tried_yet_come_first() {
    let (_, c) = user().await;
    let mut seen = HashSet::new();
    for _ in 0..2 {
        let p = c.practise("unit=1").await;
        for q in c.session_ids(&p).await {
            assert!(seen.insert(q), "{q} came back before the others were asked");
            c.answer(&p, q, if q > 20 { "1" } else { "A" }).await;
        }
    }
    let third = c.session_ids(&c.practise("unit=1").await).await;
    assert_eq!(third.iter().filter(|q| !seen.contains(q)).count(), 5, "the last five new ones, then the oldest");
}

#[tokio::test]
async fn a_small_unit_gives_what_it_has() {
    let (t, c) = user().await;
    t.edit_bank("UPDATE questions SET answer=NULL WHERE topic_id=1 AND id>3").await;
    assert_eq!(c.session_ids(&c.practise("unit=1").await).await.len(), 3);
}

#[tokio::test]
async fn two_hundred_sessions_can_be_started_in_a_day() {
    let (t, c) = user().await;
    let start = t.clock.now();
    sqlx::query("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<199) INSERT INTO practice(id,user_id,source,qids,created_at) SELECT 'p'||i, users.id, 'unit:1', '[1]', ? FROM n, users")
        .bind(start)
        .execute(&t.ctx.db)
        .await
        .unwrap();
    let last = c.practise("unit=1").await;
    let refused = c.post_fields("/practice", "unit=1").await;
    assert_eq!(refused.status(), 429);
    assert!(refused.text().await.unwrap().contains("You have started a lot of practice today. Try again tomorrow."));
    let q = c.session_ids(&last).await[0];
    assert_eq!(c.answer_status(&last, q, &t.correct(q).await).await, 200, "a session that is open goes on");
    t.clock.advance(DAY);
    c.practise("unit=1").await;
}

#[tokio::test]
async fn only_real_choices_start_a_session() {
    let (t, c) = user().await;
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE topic_id=2").await;
    for unit in ["2", "61", "-1"] {
        assert_eq!(c.post_fields("/practice", &format!("unit={unit}")).await.status(), 404, "{unit}");
    }
    for form in ["", "unit=x", "source=other"] {
        assert_eq!(c.post_fields("/practice", form).await.status(), 422, "{form}");
    }
    let r = c.post_fields("/practice", "source=retry").await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, "/mistakes"), "nothing is due");
    assert_eq!(t.count("practice").await, 0);
}

#[tokio::test]
async fn page_does_not_leak_answers() {
    let (t, c, p, q) = practice().await;
    let r = c.get(&format!("/practice/{p}")).await;
    assert_eq!(r.headers()["cache-control"], "no-store");
    let page = r.text().await.unwrap();
    assert!(!page.contains("FIXTURE-SOLUTION") && !page.contains("<p>Question"));
    assert!(page.contains("Unit 1 | WhalePrep"));
    c.answer(&p, q, &t.wrong(q).await).await;
    let page = c.page(&format!("/practice/{p}")).await;
    assert_eq!(page.matches("FIXTURE-SOLUTION").count(), 1, "only the answered one");
}

// Answering

#[tokio::test]
async fn an_answer_is_marked_at_once() {
    let (t, c, p, q) = practice().await;
    let wrong = t.wrong(q).await;
    let r = c.answer(&p, q, &wrong).await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM tries").fetch_one(&t.ctx.db).await.unwrap();
    let solution = format!("<p>FIXTURE-SOLUTION {q}</p>");
    assert_eq!(r, json!({ "right": false, "answer": t.correct(q).await, "solution_html": solution, "back_on": "tomorrow", "try_id": id, "stage": 1 }));
    let row: (i64, i64, String, i64, i64, i64, String) =
        sqlx::query_as("SELECT qid,unit_id,value,is_right,marks,ms,practice_id FROM tries").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(row, (q, 1, wrong.clone(), 0, -1, 1500, p.clone()));

    let next = c.session_ids(&p).await.into_iter().find(|id| *id != q).unwrap();
    let r = c.answer(&p, next, &t.correct(next).await).await;
    assert_eq!((&r["right"], &r["back_on"]), (&json!(true), &Value::Null));
    let marks: i64 = sqlx::query_scalar("SELECT marks FROM tries WHERE qid=?").bind(next).fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(marks, 4);

    let answers = c.session(&p).await["answers"].clone();
    assert_eq!(answers.as_object().unwrap().len(), 2);
    assert_eq!(
        answers[q.to_string()],
        json!({ "value": wrong, "right": false, "answer": t.correct(q).await, "solution_html": solution, "back_on": "tomorrow", "try_id": id, "reason": null })
    );
}

#[tokio::test]
async fn answering_twice_is_refused() {
    let (t, c, p, q) = practice().await;
    c.answer(&p, q, "A").await;
    let r = c.answer_raw(&p, q, "B").await;
    assert_eq!(r.status(), 409);
    assert_eq!(r.json::<Value>().await.unwrap()["code"], "answered");
    assert_eq!(t.count("tries").await, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_double_tap_is_marked_once() {
    let (t, c, p, _) = practice().await;
    for q in c.session_ids(&p).await {
        let (one, two) = tokio::join!(c.answer_status(&p, q, "1"), c.answer_status(&p, q, "2"));
        if q <= 20 {
            assert_eq!((one, two), (422, 422), "a number is no answer to an MCQ");
        } else {
            assert_eq!((one.min(two), one.max(two)), (200, 409));
        }
    }
    assert!(t.count("tries").await <= 5);
}

#[tokio::test]
async fn impossible_answers_are_refused() {
    let (t, c, p, q) = practice().await;
    for value in ["", "E", "a", "AB", "1e5", " "] {
        assert_eq!(c.answer_status(&p, q, value).await, 422, "{value:?}");
    }
    assert_eq!(c.answer_status(&p, 150, "1").await, 404, "not in this session");
    let mallory = t.login("Mallory").await;
    assert_eq!(mallory.answer_status(&p, q, "A").await, 404);
    assert_eq!(mallory.get(&format!("/practice/{p}")).await.status(), 404);
    assert_eq!(t.with_cookie("").answer_status(&p, q, "A").await, 401);
    assert_eq!(t.count("tries").await, 0);
}

#[tokio::test]
async fn a_question_that_lost_its_answer_leaves_the_session() {
    let (t, c, p, q) = practice().await;
    t.edit_bank(&format!("UPDATE questions SET answer=NULL WHERE id={q}")).await;
    let ids = c.session_ids(&p).await;
    assert!(ids.len() == 9 && !ids.contains(&q));
    assert_eq!(c.answer_status(&p, q, "A").await, 404);
}

#[tokio::test]
async fn a_session_ends_with_its_last_answer() {
    let (t, c, p, _) = practice().await;
    let finished = async || -> Option<i64> { sqlx::query_scalar("SELECT finished_at FROM practice").fetch_one(&t.ctx.db).await.unwrap() };
    for q in c.session_ids(&p).await {
        assert_eq!(finished().await, None);
        c.answer(&p, q, &t.correct(q).await).await;
    }
    assert!(finished().await.is_some());
}

/// The end of a session shows the chapter's island before and after.
#[tokio::test]
async fn a_session_knows_how_its_island_changed() {
    let (t, c) = user().await;
    let stages = async |p: &str| {
        let data = c.session(p).await;
        (data["stage_before"].clone(), data["stage"].clone())
    };
    // Exam answers count towards an island too, and belong to no session.
    let a = c.start(&t.paper(common::exam::RULES, &[1, 2, 3, 4]).await).await;
    let mut items = Vec::new();
    for q in 1..=4 {
        items.push(common::exam::item(q, 1, &t.wrong(q).await));
    }
    c.send(&a, "submit", &items).await;
    t.login("Ravi").await;
    t.tried("Ravi", 1, &[true; 20], t.clock.now()).await;

    let p = c.practise("unit=1").await;
    assert_eq!(stages(&p).await, (json!(1), json!(1)));
    let mut seen = Vec::new();
    for q in c.session_ids(&p).await {
        seen.push(c.answer(&p, q, &t.correct(q).await).await["stage"].as_u64().unwrap());
    }
    // 1 of 5, 2 of 6, 3 of 7, 4 of 8, 5 of 9, 6 of 10, 7 of 11, 8 of 12, 9 of 13 and 10 of 14.
    assert_eq!(seen, [1, 1, 2, 2, 3, 3, 3, 3, 3, 4]);
    assert_eq!(stages(&p).await, (json!(1), json!(4)), "the same after a reload");
    assert_eq!(c.island(1).await["stage"], 4, "and the map agrees");
    assert_eq!(stages(&c.practise("unit=2").await).await, (json!(0), json!(0)));
}

#[tokio::test]
async fn a_retry_session_has_no_island() {
    let (t, c, q) = wrong_answer().await;
    t.next_day(1);
    let p = c.practise("source=retry").await;
    let data = c.session(&p).await;
    assert_eq!((data.get("stage_before"), data.get("stage")), (Some(&Value::Null), Some(&Value::Null)));
    assert_eq!(c.answer(&p, q, &t.correct(q).await).await.get("stage"), Some(&Value::Null));
}

#[tokio::test]
async fn a_reason_can_be_given_and_changed() {
    let (t, c, p, q) = practice().await;
    let id = c.answer(&p, q, &t.wrong(q).await).await["try_id"].as_i64().unwrap();
    let send = async |id: i64, reason: &str| c.post_json(&format!("/api/tries/{id}/reason"), json!({ "reason": reason })).await.status().as_u16();
    for reason in ["concept", "calculation", "misread", "time", "guess"] {
        assert_eq!(send(id, reason).await, 200);
        assert_eq!(c.session(&p).await["answers"][q.to_string()]["reason"], reason);
    }
    assert_eq!(send(id, "bored").await, 422);
    assert_eq!(send(id + 1, "time").await, 404);
    let next = c.session_ids(&p).await.into_iter().find(|id| *id != q).unwrap();
    let right = c.answer(&p, next, &t.correct(next).await).await["try_id"].as_i64().unwrap();
    assert_eq!(send(right, "time").await, 404, "a right answer needs no reason");
    let r = t.login("Mallory").await.post_json(&format!("/api/tries/{id}/reason"), json!({ "reason": "time" })).await;
    assert_eq!(r.status(), 404);
    assert_eq!(c.post_json("/api/tries/x/reason", json!({ "reason": "time" })).await.status(), 404);
    assert_eq!(c.session(&p).await["answers"][q.to_string()]["reason"], "guess");
}

// Mistakes

#[tokio::test]
async fn mistake_comes_back_twice() {
    let (t, c, q) = wrong_answer().await;
    assert_eq!(c.due().await, 0);
    t.next_day(1);
    assert_eq!(c.due().await, 1);
    assert_eq!(c.retry_right(q).await["back_on"], "in 3 days");
    assert_eq!(c.due().await, 0);
    t.next_day(2);
    assert_eq!(c.due().await, 0);
    t.next_day(1);
    assert_eq!(c.due().await, 1);
    assert_eq!(c.retry_right(q).await["back_on"], Value::Null);
    assert_eq!(t.count("retries").await, 0);
}

#[tokio::test]
async fn twice_in_one_day_counts_once() {
    let (t, c, q) = wrong_answer().await;
    t.next_day(1);
    c.retry_right(q).await;
    c.answer_in_new_practice(q, true).await;
    assert_eq!(t.count("retries").await, 1);
}

#[tokio::test]
async fn a_retry_session_holds_every_due_mistake() {
    let (t, c) = user().await;
    let mut wrong = HashSet::new();
    for unit in [1, 4] {
        let p = c.practise(&format!("unit={unit}")).await;
        for q in c.session_ids(&p).await {
            c.answer(&p, q, &t.wrong(q).await).await;
            wrong.insert(q);
        }
    }
    t.next_day(1);
    let p = c.practise("source=retry").await;
    let data = c.session(&p).await;
    assert_eq!(data["unit_id"], Value::Null);
    assert_eq!(c.session_ids(&p).await.into_iter().collect::<HashSet<_>>(), wrong);
    assert!(c.page(&format!("/practice/{p}")).await.contains("Mistakes | WhalePrep"));
}

#[tokio::test]
async fn mistakes_that_cannot_be_practised_are_not_due() {
    let (t, c, q) = wrong_answer().await;
    t.next_day(1);
    for (gone, back) in [("answer=NULL", "answer='A'"), ("in_syllabus=0", "in_syllabus=1")] {
        t.edit_bank(&format!("UPDATE questions SET {gone} WHERE id={q}")).await;
        assert_eq!(c.due().await, 0, "{gone}");
        t.edit_bank(&format!("UPDATE questions SET {back} WHERE id={q}")).await;
        assert_eq!(c.due().await, 1);
    }
}

#[tokio::test]
async fn a_mistake_is_due_at_midnight_in_india() {
    for (made, due) in [("2026-12-23T00:30", "2026-12-24T00:00"), ("2026-12-23T23:59", "2026-12-24T00:00"), ("2026-12-23T05:00", "2026-12-24T00:00")] {
        let (t, c) = user().await;
        t.clock.set(ist(made));
        c.sit("unit=1", 9).await;
        t.clock.set(ist(due) - 1);
        assert_eq!(c.due().await, 0, "{made}");
        t.clock.set(ist(due));
        assert_eq!(c.due().await, 1, "{made}");
    }
}

#[tokio::test]
async fn other_students_mistakes_stay_with_them() {
    let (t, c) = user().await;
    let ravi = t.login("Ravi").await;
    let mine = c.sit("unit=1", 8).await;
    ravi.sit("unit=4", 3).await;
    assert!(c.page("/mistakes").await.contains(r#"<td>2</td>"#), "only two are coming back");
    t.next_day(1);
    assert_eq!((c.due().await, ravi.due().await), (2, 7));
    assert!(c.page("/mistakes").await.contains("2 mistakes to retry"));
    let retried: HashSet<i64> = c.session_ids(&c.practise("source=retry").await).await.into_iter().collect();
    assert_eq!(retried, mine[8..].iter().copied().collect());
}

#[tokio::test]
async fn a_retry_session_holds_only_what_is_due_and_usable() {
    let (t, c) = user().await;
    let old = c.sit("unit=1", 5).await;
    t.next_day(1);
    c.sit("unit=4", 5).await;
    // Of the five due today, one has lost its answer and one has left the syllabus.
    t.edit_bank(&format!("UPDATE questions SET answer=NULL WHERE id={}; UPDATE questions SET in_syllabus=0 WHERE id={}", old[5], old[6])).await;
    assert_eq!(c.due().await, 3);
    let retried: HashSet<i64> = c.session_ids(&c.practise("source=retry").await).await.into_iter().collect();
    assert_eq!(retried, old[7..].iter().copied().collect());

    // The page asks for as many as are due. Asking for more must not bring in the others.
    let user: String = sqlx::query_scalar("SELECT id FROM users").fetch_one(&t.ctx.db).await.unwrap();
    let roomy = whaleprep::practice::begin(&t.ctx, &user, whaleprep::practice::Source::Retry, 100).await.unwrap();
    assert_eq!(c.session_ids(&roomy).await.into_iter().collect::<HashSet<_>>(), retried);
}

#[tokio::test]
async fn a_retry_session_is_as_long_as_the_button_says() {
    let (t, c) = user().await;
    for unit in 1..=6 {
        for _ in 0..2 {
            c.sit(&format!("unit={unit}"), 0).await;
        }
        t.clock.advance(60_000);
    }
    t.next_day(1);
    let due = c.due().await;
    assert!(due > 100, "{due}");
    assert_eq!(c.session_ids(&c.practise("source=retry").await).await.len() as i64, due);
}

#[tokio::test]
async fn questions_another_student_tried_are_still_new_to_me() {
    let (t, c) = user().await;
    t.login("Ravi").await;
    let mine: HashSet<i64> = c.sit("unit=1", 10).await.into_iter().collect();
    for q in (1..=25).filter(|q| !mine.contains(q)) {
        sqlx::query("INSERT INTO tries(user_id,qid,unit_id,value,is_right,marks,ms,at) SELECT id,?,1,'A',1,4,0,? FROM users WHERE name='Ravi'")
            .bind(q)
            .bind(t.clock.now() + 60_000)
            .execute(&t.ctx.db)
            .await
            .unwrap();
    }
    assert!(c.session_ids(&c.practise("unit=1").await).await.iter().all(|q| !mine.contains(q)));
}

#[tokio::test]
async fn the_mistakes_page_says_what_is_coming() {
    let (t, c) = user().await;
    assert!(c.page("/mistakes").await.contains("No mistakes to retry"));
    let p = c.practise("unit=1").await;
    let ids = c.session_ids(&p).await;
    for q in &ids[..2] {
        c.answer(&p, *q, &t.wrong(*q).await).await;
    }
    let page = c.page("/mistakes").await;
    assert!(page.contains("No mistakes to retry today") && page.contains(r#"<th scope="row">Tomorrow</th><td>2</td>"#), "{page}");
    t.next_day(1);
    c.retry_right(ids[0]).await;
    let page = c.page("/mistakes").await;
    assert!(page.contains("1 mistake to retry") && page.contains(r#"<th scope="row">In 3 days</th><td>1</td>"#), "{page}");
}

// The map

#[tokio::test]
async fn islands_follow_the_latest_twenty_tries() {
    let (t, c) = user().await;
    let now = t.clock.now();
    t.tried("Asha", 1, &[false; 30], now - 5 * DAY).await;
    assert_eq!(c.island(1).await, json!({ "unit_id": 1, "name": "Unit 1", "subject": "Physics", "stage": 1, "accuracy": 0, "tries": 30 }));
    t.tried("Asha", 1, &[true; 14], now - DAY).await;
    let island = c.island(1).await;
    assert_eq!((&island["stage"], &island["accuracy"], &island["tries"]), (&json!(4), &json!(70), &json!(44)));
    let untouched = c.island(2).await;
    assert_eq!((&untouched["stage"], &untouched["accuracy"], &untouched["tries"]), (&json!(0), &Value::Null, &json!(0)));
    assert_eq!(c.voyage().await["current"], 1);
    t.tried("Asha", 4, &[true], now).await;
    assert_eq!(c.voyage().await["current"], 4);
}

/// Rounding up would claim 70% beside an unlit lighthouse.
#[tokio::test]
async fn accuracy_never_claims_more_than_the_stage() {
    let (t, c) = user().await;
    t.tried("Asha", 1, &[[true; 16].as_slice(), &[false; 7]].concat(), t.clock.now()).await;
    let recent = [[true; 13].as_slice(), &[false; 7]].concat();
    assert_eq!(recent.len(), 20);
    let island = c.island(1).await;
    assert_eq!((&island["stage"], &island["accuracy"]), (&json!(3), &json!(65)));
    t.tried("Asha", 2, &[true, true, false], t.clock.now()).await;
    assert_eq!(c.island(2).await["accuracy"], 66);
}

#[tokio::test]
async fn units_outside_the_syllabus_are_nowhere() {
    let (t, c) = user().await;
    t.tried("Asha", 1, &[true], t.clock.now()).await;
    t.tried("Asha", 2, &[false; 5], t.clock.now()).await;
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE topic_id=2").await;
    let data = c.voyage().await;
    assert_eq!(data["islands"].as_array().unwrap().iter().map(|i| i["unit_id"].as_i64().unwrap()).collect::<Vec<_>>(), [1, 3, 4, 5, 6]);
    assert_eq!(data["current"], 1);
    assert_ne!(data["next"]["unit_id"], 2);
    assert!(!c.page("/practice").await.contains("Unit 2"));
}

// What to do next

#[tokio::test]
async fn new_student_gets_a_next_step() {
    let (_, c) = user().await;
    assert!(!c.me().await["next"]["unit"].as_str().unwrap().is_empty());
}

/// `right` of ten, in the order right then wrong.
fn ten(right: usize) -> Vec<bool> {
    (0..10).map(|i| i < right).collect()
}

#[tokio::test]
async fn next_is_where_the_latest_twenty_lost_most_marks() {
    let (t, c) = user().await;
    let next = async || c.me().await["next"].clone();
    let now = t.clock.now();
    t.tried("Asha", 3, &[true, false, false], now - 90 * DAY).await;
    t.login("Ravi").await;
    t.tried("Ravi", 4, &[false; 9], now).await;
    assert_eq!(next().await, json!({ "unit_id": 3, "unit": "Unit 3", "reason": "You lost 10 marks in your last 3 questions here." }));
    t.tried("Asha", 5, &[false; 25], now - 50 * DAY).await;
    assert_eq!(next().await["reason"], "You lost 100 marks in your last 20 questions here.");
    // Twenty newer tries push all of those out of view.
    t.tried("Asha", 5, &[ten(9), ten(10)].concat(), now - DAY).await;
    assert_eq!(next().await["unit_id"], 3);
    t.tried("Asha", 2, &[false; 1], now).await;
    t.tried("Asha", 3, &[true; 18], now).await;
    assert_eq!(next().await, json!({ "unit_id": 2, "unit": "Unit 2", "reason": "You lost 5 marks on your last question here." }));
}

#[tokio::test]
async fn a_lit_chapter_is_not_suggested_for_its_losses() {
    let (t, c) = user().await;
    let now = t.clock.now();
    t.tried("Asha", 1, &[ten(7), ten(7)].concat(), now).await;
    assert_eq!(c.island(1).await["stage"], 4);
    assert_eq!(c.me().await["next"]["unit_id"], 2, "Unit 1 lost 30 marks, but its lighthouse is lit");
    t.tried("Asha", 3, &[false, true], now).await;
    assert_eq!(c.me().await["next"]["unit_id"], 3);
}

/// The reviewer's student: three chosen chapters, and better at the first one every time.
#[tokio::test]
async fn the_suggestion_moves_on() {
    let (_, c) = user().await;
    c.post_fields("/welcome", "unit=1&unit=3&unit=5").await;
    let next = async || c.me().await["next"]["unit_id"].as_i64().unwrap();
    let mut asked = Vec::new();
    for right in [6, 9, 10, 10, 10, 10, 10, 10] {
        let unit = next().await;
        asked.push(unit);
        c.sit(&format!("unit={unit}"), right).await;
    }
    assert!(asked[..6].iter().collect::<HashSet<_>>().is_superset(&HashSet::from([&1, &3, &5])), "{asked:?}");
    assert!(asked.windows(3).all(|run| run[0] != run[1] || run[1] != run[2]), "{asked:?}");
}

#[tokio::test]
async fn no_chapter_is_suggested_for_a_third_session_running() {
    let (t, c) = user().await;
    let next = async || c.me().await["next"].clone();
    c.sit("unit=4", 3).await;
    assert_eq!(next().await["unit_id"], 4);
    t.clock.advance(60_000);
    // Neither a retry session nor one left without an answer breaks the run.
    t.next_day(1);
    c.sit("source=retry", 0).await;
    c.practise("unit=1").await;
    t.clock.advance(60_000);
    c.sit("unit=4", 3).await;
    assert_eq!(next().await, json!({ "unit_id": 1, "unit": "Unit 1", "reason": "You have not tried this chapter yet." }));
    t.clock.advance(60_000);
    c.sit("unit=1", 10).await;
    assert_eq!(next().await["unit_id"], 4, "something else came between");
}

#[tokio::test]
async fn the_only_chapter_left_is_still_suggested() {
    let (t, c) = user().await;
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE topic_id<>4").await;
    for _ in 0..3 {
        c.sit("unit=4", 2).await;
        t.clock.advance(60_000);
    }
    assert_eq!(c.me().await["next"]["unit_id"], 4);
}

#[tokio::test]
async fn when_everything_is_lit_the_one_left_longest_is_next() {
    let (t, c) = user().await;
    let now = t.clock.now();
    for (unit, days) in [(1, 3), (2, 9), (3, 1), (4, 12), (5, 2), (6, 4)] {
        t.tried("Asha", unit, &ten(8), now - days * DAY).await;
    }
    assert_eq!(c.me().await["next"], json!({ "unit_id": 4, "unit": "Chemical Thermodynamics", "reason": "You last practised this 12 days ago." }));
    // A chapter that is all right so far but not lit has more to gain.
    t.tried("Asha", 3, &[true; 20], now).await;
    sqlx::query("DELETE FROM tries WHERE unit_id=3 AND id NOT IN(SELECT max(id) FROM tries)").execute(&t.ctx.db).await.unwrap();
    assert_eq!(c.me().await["next"], json!({ "unit_id": 3, "unit": "Unit 3", "reason": "You last practised this today." }));
}

#[tokio::test]
async fn next_is_then_a_chosen_chapter_then_a_new_one() {
    let (t, c) = user().await;
    let next = async || c.me().await["next"].clone();
    assert_eq!(c.post_fields("/welcome", "class=11&unit=4&unit=6").await.status(), 303);
    assert_eq!(next().await, json!({ "unit_id": 4, "unit": "Chemical Thermodynamics", "reason": "You chose this chapter when you signed up." }));
    let now = t.clock.now();
    t.tried("Asha", 4, &[true], now - 3 * DAY).await;
    assert_eq!(next().await["unit_id"], 6);
    t.tried("Asha", 6, &[true], now).await;
    assert_eq!(next().await, json!({ "unit_id": 1, "unit": "Unit 1", "reason": "You have not tried this chapter yet." }));
    t.tried("Asha", 1, &[true], now).await;
    assert_eq!(next().await["unit_id"], 3, "Unit 2 is for Class 12, and she is in Class 11");
    for unit in [3, 5, 2] {
        t.tried("Asha", unit, &[true], now).await;
    }
    assert_eq!(next().await, json!({ "unit_id": 4, "unit": "Chemical Thermodynamics", "reason": "You last practised this 3 days ago." }));
}

#[tokio::test]
async fn a_study_day_has_ten_tries_and_weeks_start_on_monday() {
    let (t, c) = user().await;
    t.clock.set(ist("2026-12-23T12:00"));
    t.tried("Asha", 1, &[true; 10], ist("2026-12-20T23:59")).await;
    assert_eq!(c.me().await["week"], json!({ "done": 0, "goal": 5 }), "Sunday was last week");
    t.tried("Asha", 1, &[true; 10], ist("2026-12-21T00:00")).await;
    t.tried("Asha", 1, &[true; 9], ist("2026-12-22T12:00")).await;
    assert_eq!(c.me().await["week"]["done"], 1);
    t.tried("Asha", 2, &[false], ist("2026-12-22T23:59")).await;
    t.tried("Asha", 2, &[false; 10], ist("2026-12-23T00:00")).await;
    assert_eq!(c.me().await["week"]["done"], 3);
    let page = c.page("/").await;
    assert!(page.contains("3 of 5 days this week"), "{page}");
    assert_eq!(page.matches(r#"<i class="on"></i>"#).count(), 6, "three squares, drawn twice");
    t.clock.set(ist("2026-12-28T00:00"));
    assert_eq!(c.me().await["week"]["done"], 0);
}

// Pages

#[tokio::test]
async fn a_new_student_is_welcomed_once() {
    let (t, c) = user().await;
    let page = c.page("/").await;
    assert!(page.contains("Where shall we start?"), "{page}");
    assert!(page.contains(r#"data-grade="12"><input type="checkbox" name="unit" value="6">Binomial Theorem and Its Simple Applications"#), "{page}");
    for form in ["", "class=12", "unit=1&unit=2&unit=3&unit=4", "unit=61", "unit=x", "class=12&unit=1&unit=99"] {
        let r = c.post_fields("/welcome", form).await;
        assert_eq!(r.status(), 422, "{form}");
        assert!(r.text().await.unwrap().contains("Pick one to three chapters."));
    }
    assert_eq!(t.count("start_units").await, 0);
    let r = c.post_fields("/welcome", "class=12&unit=2&unit=2&unit=5").await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, "/"));
    assert_eq!(t.count("start_units").await, 2);
    let class: Option<String> = sqlx::query_scalar("SELECT class FROM users").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(class.as_deref(), Some("12"));
    assert!(c.page("/").await.contains("Next stop: Unit 2"));

    assert_eq!(c.post_fields("/welcome", "class=nonsense&unit=3").await.status(), 303, "choosing again replaces the choice");
    assert_eq!(t.count("start_units").await, 1);
    let class: Option<String> = sqlx::query_scalar("SELECT class FROM users").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(class, None);
}

#[tokio::test]
async fn the_class_is_kept_when_no_chapter_was_picked() {
    let (_, c) = user().await;
    // One is always checked: the exam.
    let checked = |page: &str| page.matches(" checked").count() - 1;
    assert_eq!(checked(&c.page("/").await), 0);
    let page = c.post_fields("/welcome", "class=12").await.text().await.unwrap();
    assert!(page.contains(r#"name="class" value="12" checked"#) && checked(&page) == 1, "{page}");
    assert_eq!(checked(&c.post_fields("/welcome", "class=13").await.text().await.unwrap()), 0);
}

#[tokio::test]
async fn the_welcome_page_can_be_skipped() {
    let (t, c) = user().await;
    assert!(c.page("/").await.contains(r#"name="skip""#));
    let r = c.post_fields("/welcome", "class=11&unit=61&skip=1").await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, "/"));
    assert!(c.page("/").await.contains("Next stop: Unit 1"), "it is not shown again");
    assert_eq!(t.count("start_units").await, 0);
    let class: Option<String> = sqlx::query_scalar("SELECT class FROM users").fetch_one(&t.ctx.db).await.unwrap();
    assert_eq!(class.as_deref(), Some("11"));
}

#[tokio::test]
async fn a_student_with_tries_goes_straight_to_the_map() {
    let (t, c) = user().await;
    t.tried("Asha", 1, &[true], t.clock.now()).await;
    let page = c.page("/").await;
    assert!(page.contains("Next stop:") && page.contains("Nothing to retry today"), "{page}");
    assert!(page.contains("22 January 2025, morning shift"), "{page}");
    c.submit(&c.sit_real(1).await).await;
    assert!(!c.page("/").await.contains("Sit a real paper"), "there is no other paper to suggest");
}

#[tokio::test]
async fn the_practice_page_lists_every_unit_with_its_progress() {
    let (t, c) = user().await;
    t.tried("Asha", 3, &[true, false], t.clock.now()).await;
    let page = c.page("/practice").await;
    assert!(page.contains("<b>Unit 1</b><span>Not started</span>"), "{page}");
    assert!(page.contains("<b>Unit 3</b><span>Greenery, 50% right lately</span>"), "{page}");
    assert!(page.contains(r#"aria-current="page">Practice"#) && !page.contains(r#"aria-current="page">Mistakes"#));
}

#[tokio::test]
async fn learning_pages_need_a_student() {
    let t = common::spawn().await;
    let visitor = t.with_cookie("");
    for path in ["/practice", "/practice/p", "/mistakes"] {
        let next = path.replace('/', "%2F");
        assert_eq!(visitor.get(path).await.headers()["location"], format!("/sign-in?next={next}"));
    }
    for path in ["/practice", "/welcome"] {
        assert_eq!(visitor.post_fields(path, "unit=1").await.headers()["location"], "/sign-in");
    }
    assert_eq!(visitor.post_json("/api/tries/1/reason", json!({ "reason": "time" })).await.status(), 401);
}

#[tokio::test]
async fn the_front_page_shows_a_real_question_and_real_counts() {
    let t = common::spawn().await;
    // Question 1 has a figure, 2 is not verified and 3 is out of the syllabus.
    t.edit_bank(
        r#"UPDATE questions SET stem='<img src="/static/qimg/a.png">' WHERE id=1; UPDATE questions SET answer=NULL WHERE id=2; UPDATE questions SET in_syllabus=0 WHERE id=3;
           WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<1000)
           INSERT INTO questions(id,source_id,topic_id,paper_id,paper_ord,kind,stem,options,answer,solution,difficulty,year,in_syllabus) SELECT 1000+i,'more-'||i,2,NULL,NULL,'NUM','<p>x</p>','[]','1','<p>s</p>','Easy',2002,1 FROM n;"#,
    )
    .await;
    let page = t.with_cookie("").page("/").await;
    let sample = script_data(&page, "sample-data");
    assert_eq!(
        sample,
        json!({
            "id": 4, "subject": "Physics", "unit": "Unit 1", "kind": "mcq", "stem": "<p>Question 4: \\(x_{3}\\)</p>",
            "options": ["Option A of 4", "Option B of 4", "Option C of 4", "Option D of 4"], "answer": "D", "solution": "<p>FIXTURE-SOLUTION 4</p>",
        })
    );
    for words in ["From JEE Main, 22 January 2025, morning shift.", "1,146 questions", "1 full papers", "2002 to 2025"] {
        assert!(page.contains(words), "{words}: {page}");
    }
}
