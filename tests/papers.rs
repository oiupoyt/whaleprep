mod common;

use std::collections::{BTreeMap, HashSet};

use common::papers::user;
use serde_json::json;
use whaleprep::bank::Kind;

#[tokio::test]
async fn asks_for_40_gets_40() {
    let (t, c) = user().await;
    let p = c.build(json!({ "count": 40, "minutes": 45 })).await;
    assert_eq!(t.paper_len(&p).await, 40);
    assert_eq!(t.minutes(&p).await, 45);
    assert_eq!(t.qids(&p).await.into_iter().collect::<HashSet<_>>().len(), 40, "no repeats");
}

/// One chapter holds 25 questions. Asking for 10 must draw different ones, not the same in another order.
#[tokio::test]
async fn same_choice_gives_a_new_paper() {
    let (t, c) = user().await;
    let mut drawn = HashSet::new();
    for _ in 0..3 {
        let mut qids = t.qids(&c.build(json!({ "count": 10, "units": [1] })).await).await;
        qids.sort();
        drawn.insert(qids);
    }
    assert_eq!(drawn.len(), 3);
}

#[tokio::test]
async fn filters_apply() {
    let (t, c) = user().await;
    let p = c.build(json!({ "count": 5, "difficulty": ["Hard"], "years": [2024] })).await;
    for q in t.questions(&p).await {
        assert_eq!((q.difficulty.as_str(), q.year), ("Hard", 2024));
    }
    let p = c.build(json!({ "count": 40, "units": [2, 6], "difficulty": ["Easy", "Hard", "Medium"], "years": [2022, 2023, 2024] })).await;
    assert!(t.questions(&p).await.iter().all(|q| [2, 6].contains(&q.unit_id)));
}

#[tokio::test]
async fn too_few_is_reported() {
    let (t, c) = user().await;
    let r = c.build_raw(json!({ "count": 90, "units": [1], "years": [2024] })).await;
    assert_eq!(r.status(), 422);
    assert!(r.text().await.unwrap().contains("Only "));
    let r = c.build_raw(json!({ "count": 26, "units": [1] })).await;
    assert_eq!(r.status(), 422);
    let said = r.json::<serde_json::Value>().await.unwrap()["error"].clone();
    assert_eq!(said, "Only 25 questions match. Ask for fewer or change your choices.");
    assert_eq!(t.count("papers").await, 0);
}

#[tokio::test]
async fn the_count_matches_what_can_be_built() {
    let (t, c) = user().await;
    assert_eq!(c.available(json!({ "units": [1] })).await, 25);
    assert_eq!(c.available(json!({})).await, 148, "120 and 125 have no answer");
    assert_eq!(c.available(json!({ "difficulty": ["Hard"], "years": [2024] })).await, 6);
    assert_eq!(c.available(json!({ "units": [999] })).await, 0);
    let p = c.build(json!({ "count": 25, "units": [1] })).await;
    assert_eq!(t.paper_len(&p).await, 25);
}

#[tokio::test]
async fn size_and_time_have_limits() {
    let (_, c) = user().await;
    for (want, part) in [
        (json!({ "count": 4 }), "between 5 and 90"),
        (json!({ "count": 91 }), "between 5 and 90"),
        (json!({ "count": 10, "minutes": 4 }), "between 5 and 180"),
        (json!({ "count": 10, "minutes": 181 }), "between 5 and 180"),
        (json!({ "count": -1 }), "could not be read"),
        (json!({ "count": 10, "unseen": true }), "could not be read"),
    ] {
        let r = c.build_raw(want.clone()).await;
        assert_eq!(r.status(), 422, "{want}");
        let body = r.text().await.unwrap();
        assert!(body.contains(part), "{want}: {body}");
    }
}

#[tokio::test]
async fn subjects_stay_together() {
    let (t, c) = user().await;
    let p = c.build(json!({ "count": 30 })).await;
    let mut subjects = t.subjects(&p).await;
    subjects.dedup();
    assert_eq!(subjects, ["Physics", "Chemistry", "Maths"]);

    let questions = t.questions(&c.build(json!({ "count": 90 })).await).await;
    for pair in questions.windows(2) {
        let back_to_mcq = pair[0].kind == Kind::Num && pair[1].kind == Kind::Mcq;
        assert!(!back_to_mcq || pair[0].subject != pair[1].subject, "{} comes after a numerical", pair[1].id);
    }
}

#[tokio::test]
async fn questions_are_spread_over_subjects_and_units() {
    let (t, c) = user().await;
    let tally = async |want| {
        let (mut subjects, mut units) = (BTreeMap::new(), BTreeMap::new());
        for q in t.questions(&c.build(want).await).await {
            *subjects.entry(q.subject).or_insert(0) += 1;
            *units.entry(q.unit_id).or_insert(0) += 1;
        }
        (subjects.into_values().collect::<Vec<i32>>(), units.into_values().collect::<Vec<i32>>())
    };
    assert_eq!(tally(json!({ "count": 30 })).await, (vec![10, 10, 10], vec![5; 6]));
    let (subjects, _) = tally(json!({ "count": 31 })).await;
    assert_eq!((subjects.iter().min(), subjects.iter().max()), (Some(&10), Some(&11)));
    // Two subjects share 60, but unit 1 holds only 25, so Chemistry makes up the rest.
    let (subjects, units) = tally(json!({ "count": 60, "units": [1, 3, 4] })).await;
    assert_eq!(subjects, [35, 25]);
    assert!(units[0] == 25 && (units[1] - units[2]).abs() == 1, "{units:?}");
}

#[tokio::test]
async fn unseen_only_skips_tried() {
    let (t, c) = user().await;
    let seen = c.try_some(10).await;
    let p = c.build(json!({ "count": 20, "unseen_only": true })).await;
    assert!(t.qids(&p).await.iter().all(|q| !seen.contains(q)));
    assert_eq!(c.available(json!({ "unseen_only": true })).await, 138);
    assert_eq!(c.available(json!({})).await, 148);
    let friend = t.login("Friend").await;
    assert_eq!(friend.available(json!({ "unseen_only": true })).await, 148, "another student has not seen them");
}

#[tokio::test]
async fn removed_topics_and_unverified_answers_stay_out() {
    let (t, c) = user().await;
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE topic_id=2 OR id=26 OR id=1").await;
    assert_eq!(c.available(json!({})).await, 148 - 26);
    let p = c.build(json!({ "count": 47, "units": [1, 2, 5] })).await;
    let got = t.questions(&p).await;
    assert!(got.iter().all(|q| q.unit_id != 2 && ![1, 120, 125].contains(&q.id)));

    let page = c.page("/papers/new").await;
    assert!(page.contains(r#"value="1"><span>Unit 1</span> <small>24</small>"#) && !page.contains("Unit 2"), "a unit with nothing left is hidden: {page}");
    assert!(page.contains(r#"name="years" value="2025">2025"#), "{page}");
}

#[tokio::test]
async fn a_custom_paper_is_marked_like_the_current_exam() {
    let (t, c) = user().await;
    let p = c.build(json!({ "count": 30, "units": [1, 2] })).await;
    let a = c.start(&p).await;
    c.submit(&a).await;
    assert_eq!(t.max_score(&a).await, 120, "every numerical counts");
    assert_eq!(t.title(&p).await, "Physics, 30 questions");
    assert_eq!(t.title(&c.build(json!({ "count": 5, "units": [3] })).await).await, "Unit 3, 5 questions");
    assert_eq!(t.title(&c.build(json!({ "count": 5, "units": [1, 6] })).await).await, "Physics and Maths, 5 questions");
    assert_eq!(t.title(&c.build(json!({ "count": 5 })).await).await, "Physics, Chemistry and Maths, 5 questions");
}

#[tokio::test]
async fn a_real_paper_keeps_its_order_rules_and_time() {
    let (t, c) = user().await;
    t.edit_bank(r#"UPDATE papers SET minutes=170, rules='{"right":4,"wrong":-1,"num_wrong":0,"num_max":5}'"#).await;
    let a = c.sit_real(1).await;
    let p = t.paper_of(&a).await;
    assert_eq!(t.qids(&p).await, t.bank_paper().await);
    assert_eq!(t.minutes(&p).await, 170);
    assert_eq!(t.title(&p).await, "JEE Main 2025 (Online) 22nd January Morning Shift");
    assert_eq!(c.exam_data(&a).await["num_max"], 5);
}

#[tokio::test]
async fn opening_a_real_paper_twice_continues_it() {
    let (t, c) = user().await;
    let (one, two) = tokio::join!(c.sit_real(1), c.sit_real(1));
    assert_eq!(one, two, "a double click");
    c.submit(&one).await;
    let again = c.sit_real(1).await;
    assert_ne!(again, one);
    assert_eq!(t.paper_of(&again).await, t.paper_of(&one).await);
    assert_ne!(t.paper_of(&t.login("Friend").await.sit_real(1).await).await, t.paper_of(&one).await);
}

#[tokio::test]
async fn a_corrected_real_paper_is_used_from_then_on() {
    let (t, c) = user().await;
    let old = c.sit_real(1).await;
    c.submit(&old).await;
    t.edit_bank("UPDATE questions SET paper_id=NULL, paper_ord=NULL WHERE id=2").await;
    let new = c.sit_real(1).await;
    assert_eq!(t.paper_len(&t.paper_of(&new).await).await, 74);
    assert_eq!(t.paper_len(&t.paper_of(&old).await).await, 75, "the old result keeps its questions");
}

#[tokio::test]
async fn new_rules_or_time_reach_the_next_sitting() {
    let (t, c) = user().await;
    let mut last = c.sit_real(1).await;
    for (change, minutes, limit) in [("minutes=170", 170, json!(null)), (r#"rules='{"right":4,"wrong":-1,"num_wrong":0,"num_max":5}'"#, 170, json!(5))] {
        c.submit(&last).await;
        t.edit_bank(&format!("UPDATE papers SET {change}")).await;
        last = c.sit_real(1).await;
        assert_eq!((t.minutes(&t.paper_of(&last).await).await, c.exam_data(&last).await["num_max"].clone()), (minutes, limit), "{change}");
    }
}

/// A new bank must not hide a paper the student is in the middle of.
#[tokio::test]
async fn an_open_real_paper_is_continued_whatever_the_bank_says_now() {
    let (t, c) = user().await;
    let open = c.sit_real(1).await;
    c.save(&open, 1, 1, "A").await;
    for change in ["UPDATE papers SET minutes=170", "UPDATE questions SET paper_id=NULL, paper_ord=NULL WHERE id=2", "UPDATE papers SET published=0"] {
        t.edit_bank(change).await;
        assert_eq!(c.sit_real(1).await, open, "{change}");
    }
    t.edit_bank("UPDATE papers SET published=1").await;
    t.clock.set(t.deadline(&open).await + 30_001);
    let next = c.sit_real(1).await;
    assert_ne!(next, open, "its time is up");
    assert_eq!(t.paper_len(&t.paper_of(&next).await).await, 74);
}

#[tokio::test]
async fn an_open_real_paper_from_a_friends_link_is_continued_too() {
    let (t, c) = user().await;
    let friends = t.login("Friend").await.sit_real(1).await;
    let mine = c.start(&t.paper_of(&friends).await).await;
    assert_eq!(c.sit_real(1).await, mine);
}

#[tokio::test]
async fn only_published_papers_can_be_seen_or_taken() {
    let (t, c) = user().await;
    let title = "22 January, morning shift";
    assert!(c.page("/papers").await.contains(title));
    t.edit_bank("UPDATE papers SET published=0").await;
    assert!(!c.page("/papers").await.contains(title));
    for id in ["1", "2", "x", "99999999999999999999"] {
        assert_eq!(c.post(&format!("/papers/real/{id}")).await.status(), 404, "{id}");
    }
    assert_eq!(t.count("papers").await, 0);
}

/// Listing the units and papers reads the whole question table, and every home page needs both.
#[tokio::test]
async fn the_bank_is_counted_again_only_when_its_file_changes() {
    let (t, _) = user().await;
    let papers = async || whaleprep::papers::real_papers(&t.ctx).await.unwrap().len();
    let units = async || whaleprep::bank::units(&t.ctx).await.unwrap().len();
    let before = (papers().await, units().await);
    let file = std::fs::File::options().write(true).open(&t.ctx.cfg.bank_db).unwrap();
    let written = file.metadata().unwrap().modified().unwrap();
    t.edit_bank("UPDATE papers SET published=0; UPDATE questions SET in_syllabus=0 WHERE topic_id=2").await;
    file.set_modified(written).unwrap();
    assert_eq!((papers().await, units().await), before);
    file.set_modified(written + std::time::Duration::from_secs(1)).unwrap();
    assert_eq!((papers().await, units().await), (0, before.1 - 1));
}

#[tokio::test]
async fn a_real_paper_can_name_its_day() {
    let (t, _) = user().await;
    let name = async || {
        let paper = whaleprep::papers::real_papers(&t.ctx).await.unwrap().remove(0);
        (paper.when(), paper.day())
    };
    assert_eq!(name().await, ("22 January 2025, morning shift".into(), "22 January, morning shift".into()));
    t.edit_bank("UPDATE papers SET date='2025-04-08', shift=2").await;
    assert_eq!(name().await, ("8 April 2025, evening shift".into(), "8 April, evening shift".into()));
}

#[tokio::test]
async fn the_list_says_what_a_real_paper_is_missing() {
    let (t, c) = user().await;
    let page = c.page("/papers").await;
    assert!(!page.contains("questions available"), "a full paper says nothing: {page}");
    assert!(page.contains("2 questions are not marked"), "{page}");
    t.edit_bank("UPDATE questions SET paper_id=NULL WHERE id IN(2,3,120)").await;
    let page = c.page("/papers").await;
    assert!(page.contains("72 of 75 questions available"), "{page}");
    assert!(page.contains("1 question is not marked"), "{page}");
}

#[tokio::test]
async fn a_new_paper_comes_with_its_link() {
    let (t, c) = user().await;
    let r: serde_json::Value = c.build_raw(json!({ "count": 10 })).await.json().await.unwrap();
    let paper = r["start_url"].as_str().unwrap().split('/').nth(2).unwrap().to_string();
    assert_eq!(r["share_url"], t.share_url(&paper).await);
}

#[tokio::test]
async fn friend_can_take_a_shared_paper() {
    let (t, c) = user().await;
    let p = c.build(json!({ "count": 10 })).await;
    let f = t.login("Friend").await;
    let page = f.page(&t.share_url(&p).await).await;
    assert!(!page.contains("Correct answer") && !page.contains("FIXTURE-SOLUTION") && !page.contains("Option A"), "{page}");
    assert!(page.contains("10 questions") && page.contains("60 minutes"), "{page}");
    assert!(page.contains(&format!(r#"action="/papers/{p}/start""#)), "{page}");
    assert!(!page.contains("Asha"), "a link says nothing about who made it");
    assert_eq!(f.post(&format!("/papers/{p}/start")).await.status(), 303);
}

#[tokio::test]
async fn a_visitor_with_a_link_is_asked_to_sign_in() {
    let (t, c) = user().await;
    let url = t.share_url(&c.build(json!({ "count": 10 })).await).await;
    let visitor = t.with_cookie("");
    let page = visitor.page(&url).await;
    assert!(page.contains(&format!("/sign-in?next={}", url.replace('/', "%2F"))), "{page}");
    assert!(!page.contains("/start"), "{page}");
    assert_eq!(visitor.get("/s/not-a-link").await.status(), 404);
}

#[tokio::test]
async fn papers_need_a_student() {
    let t = common::spawn().await;
    let visitor = t.with_cookie("");
    assert_eq!(visitor.get("/papers").await.headers()["location"], "/sign-in?next=%2Fpapers");
    assert_eq!(visitor.build_raw(json!({ "count": 10 })).await.status(), 401);
    assert_eq!(visitor.post_json("/api/papers/count", json!({})).await.status(), 401);
    assert_eq!(visitor.post("/papers/real/1").await.headers()["location"], "/sign-in");
}

#[tokio::test]
async fn fifty_unstarted_papers_are_kept() {
    let (t, c) = user().await;
    let friend = t.login("Friend").await;
    let theirs = friend.build(json!({ "count": 5 })).await;
    c.sit_real(1).await;
    let mut mine = Vec::new();
    for _ in 0..52 {
        mine.push(c.build(json!({ "count": 5 })).await);
        if mine.len() == 3 {
            c.start(&mine[0]).await;
            friend.start(&mine[1]).await;
        }
    }
    // The first two were started, one of them only by a friend, so the 50 after them all fit.
    let kept: Vec<String> = sqlx::query_scalar("SELECT id FROM papers").fetch_all(&t.ctx.db).await.unwrap();
    assert!(mine.iter().chain([&theirs]).all(|p| kept.contains(p)));
    assert_eq!(kept.len(), 54);

    let newest = c.build(json!({ "count": 5 })).await;
    let kept: Vec<String> = sqlx::query_scalar("SELECT id FROM papers").fetch_all(&t.ctx.db).await.unwrap();
    assert!(!kept.contains(&mine[2]), "the oldest unstarted one goes");
    assert!(kept.contains(&newest) && kept.contains(&mine[3]) && kept.contains(&mine[0]) && kept.contains(&mine[1]) && kept.contains(&theirs));
    assert_eq!((kept.len(), t.paper_len(&mine[2]).await), (54, 0));
}
