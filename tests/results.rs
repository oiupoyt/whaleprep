mod common;

use std::collections::BTreeSet;

use common::exam::{exam, item, script_data};
use common::papers::user;
use common::{Client, TestApp};
use serde_json::{Value, json};

const HOUR: i64 = 3_600_000;

fn ist(at: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(&format!("{at}:00+05:30")).unwrap().timestamp_millis()
}

async fn result(c: &Client, attempt: &str) -> (String, Value) {
    let page = c.page(&format!("/result/{attempt}")).await;
    let data = script_data(&page, "result-data");
    (page, data)
}

/// Text with runs of white space made single, as a browser shows it.
fn words(page: &str) -> String {
    page.split_whitespace().collect::<Vec<_>>().join(" ")
}

// The result page

#[tokio::test]
async fn the_result_shows_every_question_with_its_answer() {
    let (t, c, a, _) = exam().await;
    // 1 is right, 2 and 21 are wrong, 120 and 125 cannot be marked, 3 is blank.
    let items = [item(1, 1, "A"), item(2, 1, "A"), item(21, 1, "9"), item(120, 1, "A"), item(3, 1, "")];
    c.send(&a, "submit", &items).await;
    let (page, data) = result(&c, &a).await;
    let page = words(&page);
    for part in [
        "<strong data-score>2</strong> of 292", "<dt>Right</dt><dd>1</dd>", "<dt>Wrong</dt><dd>2</dd>", "<dt>Not answered</dt><dd>70</dd>",
        "<dt>Not marked</dt><dd>2</dd>", r#"<th scope="row">Physics</th><td>1</td><td>2</td><td>22</td><td>2</td>"#,
        r#"<th scope="row">Unit 5</th><td>0</td><td>0</td><td>23</td><td>0</td>"#, "Fixture &#60;paper&#62;",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert!(page.contains(&format!(r#"data-url="{}""#, t.share_url(&t.paper_of(&a).await).await)));

    assert_eq!((&data["attempt"], &data["num_max"]), (&json!(a), &Value::Null));
    let q = |n: usize| data["questions"][n].clone();
    assert_eq!(
        q(1),
        json!({
            "id": 2, "source": "JEE Main, 22 January 2025, morning shift", "subject": "Physics", "unit": "Unit 1", "kind": "mcq", "stem": "<p>Question 2: \\(x_{1}\\)</p>",
            "options": ["Option A of 2", "Option B of 2", "Option C of 2", "Option D of 2"],
            "value": "A", "answer": "B", "outcome": "wrong", "marks": -1, "solution": "<p>FIXTURE-SOLUTION 2</p>",
        })
    );
    let seen = [0, 2, 20, 69, 74].map(|n| (q(n)["value"].clone(), q(n)["answer"].clone(), q(n)["outcome"].clone(), q(n)["marks"].clone()));
    let want = [("A", json!("A"), "right", 4), ("", json!("C"), "blank", 0), ("9", json!("20.5"), "wrong", -1), ("A", Value::Null, "not_marked", 0), ("", Value::Null, "not_marked", 0)];
    assert_eq!(seen, want.map(|(value, answer, outcome, marks)| (json!(value), answer, json!(outcome), json!(marks))));
}

#[tokio::test]
async fn at_most_three_next_steps_and_each_one_works() {
    let (t, c) = user().await;
    let a = c.start(&t.paper(common::exam::RULES, &[1, 2, 26, 51, 52, 53, 76, 101]).await).await;
    // Wrong: 2 in unit 1, 1 in unit 2, 3 in unit 3, 1 in unit 4 and 1 in unit 5.
    let mut items = Vec::new();
    for q in [1, 2, 26, 51, 52, 53, 76, 101] {
        items.push(item(q, 1, &t.wrong(q).await));
    }
    t.edit_bank("UPDATE questions SET in_syllabus=0 WHERE topic_id=2").await;
    c.send(&a, "submit", &items).await;
    let page = words(&result(&c, &a).await.0);
    let units: Vec<&str> = page.split(r#"name="unit" value=""#).skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
    assert_eq!(units, ["3", "1", "4"], "unit 2 has left the syllabus, so practice would have nothing");
    assert!(page.contains("<b>Unit 3</b><span>3 wrong here, which cost 15 marks.</span>"), "{page}");
    assert!(page.contains("<b>Chemical Thermodynamics</b><span>1 wrong here, which cost 5 marks.</span>"), "{page}");
    for unit in units {
        c.practise(&format!("unit={unit}")).await;
    }
}

#[tokio::test]
async fn units_with_one_name_in_two_subjects_stay_apart() {
    let (t, c, a, _) = exam().await;
    t.edit_bank("UPDATE units SET name='Unit 1' WHERE id=3").await;
    c.send(&a, "submit", &[item(1, 1, "B"), item(51, 1, "A")]).await;
    let page = words(&result(&c, &a).await.0);
    assert!(page.contains(r#"<th scope="row">Unit 1</th><td>0</td><td>1</td><td>24</td><td>-1</td>"#), "{page}");
    assert!(page.contains(r#"<th scope="row">Unit 1</th><td>1</td><td>0</td><td>24</td><td>4</td>"#), "{page}");
}

#[tokio::test]
async fn a_paper_without_mistakes_suggests_another() {
    let (_, c, a, _) = exam().await;
    c.save(&a, 1, 1, "A").await;
    c.submit(&a).await;
    assert!(result(&c, &a).await.0.contains("No chapter cost you marks"));
}

/// Marks were given by the answers of the day. A correction in the bank must not contradict them.
#[tokio::test]
async fn a_result_stands_when_the_bank_changes() {
    let (t, c, a, _) = exam().await;
    c.send(&a, "submit", &[item(1, 1, "A"), item(2, 1, "A"), item(125, 1, "7")]).await;
    t.edit_bank("UPDATE questions SET answer='B' WHERE id=1; UPDATE questions SET answer='7' WHERE id=125; DELETE FROM questions WHERE id IN(2,3)").await;
    let (page, data) = result(&c, &a).await;
    assert!(page.contains("<strong data-score>3</strong> of 292"), "{page}");
    let q = |n: usize| (data["questions"][n]["outcome"].clone(), data["questions"][n]["marks"].clone(), data["questions"][n]["answer"].clone());
    assert_eq!(q(0), (json!("right"), json!(4), json!("B")));
    assert_eq!(q(74), (json!("not_marked"), json!(0), Value::Null), "it had no answer to mark by");
    assert_eq!(q(1), (json!("wrong"), json!(-1), Value::Null), "still counted, though the question has gone");
    let gone = &data["questions"][2];
    assert_eq!((&gone["outcome"], &gone["subject"], &gone["options"], &gone["solution"]), (&json!("not_marked"), &json!("Physics"), &json!([]), &json!("")));
    assert!(gone["stem"].as_str().unwrap().contains("no longer available"));
}

#[tokio::test]
async fn only_the_students_own_finished_papers_have_results() {
    let (t, c, a, _) = exam().await;
    let path = format!("/result/{a}");
    let r = c.get(&path).await;
    assert_eq!(r.headers()["location"], format!("/exam/{a}"), "not finished");
    assert_eq!(t.login("Mallory").await.get(&path).await.status(), 404);
    assert_eq!(c.get("/result/nope").await.status(), 404);
    assert_eq!(t.with_cookie("").get(&path).await.headers()["location"], format!("/sign-in?next=%2Fresult%2F{a}"));
    t.clock.set(t.deadline(&a).await + 4 * HOUR);
    assert!(c.page(&path).await.contains("Your result"), "opening it closes an overdue paper");
}

// The list of papers

#[tokio::test]
async fn the_papers_page_lists_open_and_finished_papers() {
    let (t, c) = user().await;
    assert!(c.page("/papers").await.contains("Papers you finish appear here"));
    t.clock.set(ist("2026-12-23T23:58"));
    let a = c.sit_real(1).await;
    let page = words(&c.page("/papers").await);
    assert!(page.contains("is still open and its clock is running.") && page.contains(&format!(r#"href="/exam/{a}">Carry on"#)), "{page}");
    assert!(page.contains("<summary>2025</summary>") && page.contains("Begin this paper"));

    c.send(&a, "submit", &[item(1, 1, "A"), item(2, 1, "A")]).await;
    let page = words(&c.page("/papers").await);
    assert!(!page.contains("still open"), "{page}");
    assert!(page.contains(&format!(r#"href="/result/{a}""#)) && page.contains("<span>23 December 2026</span>") && page.contains("<strong>3 of 292</strong>"), "{page}");

    let left = c.start(&c.build(json!({ "count": 5, "minutes": 5 })).await).await;
    t.clock.advance(HOUR);
    let page = words(&c.page("/papers").await);
    assert!(!page.contains("still open") && page.contains(&format!("/result/{left}")), "time ran out: {page}");
    assert!(page.find(&left) < page.find(&a), "newest first");
    assert!(page.contains("<span>24 December 2026</span>"), "days change at midnight in India: {page}");
    assert!(!t.login("Friend").await.page("/papers").await.contains(&a));
}

// The account

#[tokio::test]
async fn the_goal_can_be_changed() {
    let (_, c) = user().await;
    assert!(c.page("/you").await.contains(r#"<option value="5" selected>"#));
    let r = c.post_fields("/account/goal", "days=3").await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (303, "/you"));
    assert!(c.page("/you").await.contains(r#"<option value="3" selected>"#));
    assert_eq!(c.me().await["week"]["goal"], 3);
    for form in ["days=0", "days=8", "days=x", ""] {
        assert_eq!(c.post_fields("/account/goal", form).await.status(), 422, "{form}");
    }
    assert_eq!(c.me().await["goal_days"], 3);
}

#[tokio::test]
async fn the_theme_follows_the_account_to_a_new_browser() {
    let (t, c) = user().await;
    assert_eq!(c.post_json("/api/theme", json!({ "theme": "dark" })).await.status(), 200);
    assert!(t.login("Asha").await.page("/you").await.contains(r#"data-theme="dark""#));
    assert_eq!(c.post_json("/api/theme", json!({ "theme": "pink" })).await.status(), 422);
    assert_eq!(c.me().await["theme"], "dark");
    assert_eq!(t.with_cookie("").post_json("/api/theme", json!({ "theme": "dark" })).await.status(), 401);
}

#[tokio::test]
async fn answering_with_keys_can_be_turned_off() {
    let (t, c) = user().await;
    assert_eq!(c.me().await["letter_keys"], true, "on to begin with");
    let set = async |c: &Client, body: Value| c.post_json("/api/keys", body).await.status().as_u16();
    assert_eq!(set(&c, json!({ "on": false })).await, 200);
    assert_eq!(c.me().await["letter_keys"], false);
    assert_eq!(t.login("Asha").await.me().await["letter_keys"], false, "it belongs to the account");
    assert_eq!(t.login("Friend").await.me().await["letter_keys"], true);
    assert_eq!(set(&c, json!({ "on": "yes" })).await, 422);
    assert_eq!(set(&t.with_cookie(""), json!({ "on": true })).await, 401);
    assert_eq!(set(&c, json!({ "on": true })).await, 200);
    assert_eq!(c.me().await["letter_keys"], true);
}

#[tokio::test]
async fn the_account_page_shows_whose_it_is() {
    let t = common::spawn_with_google().await;
    let token = common::google::token("g1", "asha@example.com", "Asha <b>");
    let r = t.sign_in(&token, "/").await;
    let c = t.with_cookie(&common::set_cookie(&r, "wp").unwrap());
    let page = c.page("/you").await;
    assert!(page.contains("<h1>Asha &#60;b&#62;</h1>") && page.contains("Signed in with Google as asha@example.com"), "{page}");
    let r = t.with_cookie("").get("/you").await;
    assert_eq!(r.headers()["location"], "/sign-in?next=%2Fyou");
}

#[tokio::test]
async fn anyone_can_read_the_privacy_page_and_terms() {
    let (t, c) = user().await;
    let visitor = t.with_cookie("");
    for who in [&c, &visitor] {
        assert!(who.page("/privacy").await.contains("Google account ID") && who.page("/terms").await.contains("Using WhalePrep"));
    }
    assert!(!visitor.page("/privacy").await.contains("GoatCounter"));
    let counted = common::spawn_with(|cfg| cfg.stats_origin = Some("https://stats.example".into())).await;
    assert!(counted.get("/privacy").await.text().await.unwrap().contains("GoatCounter"));
}

// Links

/// Addresses inside this site in `name="..."` attributes.
fn attributes(page: &str, name: &str) -> BTreeSet<String> {
    let before = format!(r#" {name}=""#);
    let found = page.split(&before).skip(1).map(|rest| rest.split('"').next().unwrap());
    found.filter(|address| address.starts_with('/')).map(|address| address.split('#').next().unwrap().replace("&#38;", "&")).collect()
}

/// Follows every link from every page reached, and gives the pages and the addresses forms post to.
async fn crawl(c: &Client, start: &[String]) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut todo, mut seen, mut forms) = (start.to_vec(), BTreeSet::new(), BTreeSet::new());
    while let Some(path) = todo.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let r = c.get(&path).await;
        assert!(r.status().as_u16() < 400, "{path} gives {}", r.status());
        if let Some(next) = r.headers().get("location") {
            todo.push(next.to_str().unwrap().into());
        } else if r.headers()["content-type"].to_str().unwrap().starts_with("text/html") {
            let page = r.text().await.unwrap();
            todo.extend(attributes(&page, "href"));
            todo.extend(attributes(&page, "src"));
            forms.extend(attributes(&page, "action"));
        }
    }
    (seen, forms)
}

async fn a_busy_student() -> (TestApp, Client, Vec<String>) {
    let (t, c) = user().await;
    let done = c.sit_real(1).await;
    c.send(&done, "submit", &[item(1, 1, "B")]).await;
    let session = c.practise("unit=1").await;
    let open = c.start(&c.build(json!({ "count": 5 })).await).await;
    let share = t.share_url(&t.paper_of(&open).await).await;
    let pages = ["/", "/practice", "/papers", "/papers/new", "/mistakes", "/you", "/sign-in", "/sign-in?next=/papers", "/privacy", "/terms"];
    let mut pages: Vec<String> = pages.iter().map(|page| page.to_string()).collect();
    pages.extend([format!("/exam/{open}"), format!("/result/{done}"), format!("/practice/{session}"), share]);
    (t, c, pages)
}

#[tokio::test]
async fn no_page_has_a_dead_link() {
    let (t, c, pages) = a_busy_student().await;
    let (seen, forms) = crawl(&c, &pages).await;
    assert!(seen.len() > 25 && seen.iter().any(|path| path.contains(".css?v=")), "{seen:?}");

    let visitor = t.with_cookie("");
    let (_, more) = crawl(&visitor, &pages).await;
    let newcomer = t.login("Newcomer").await;
    let (_, welcome) = crawl(&newcomer, &["/".to_string()]).await;
    assert!(welcome.contains("/welcome"));

    // Signing out and deleting come last, because nothing works after them.
    let mut forms: Vec<String> = forms.into_iter().chain(more).chain(welcome).collect();
    forms.sort_by_key(|path| (path == "/account/delete", path == "/sign-out"));
    assert!(forms.contains(&"/account/delete".to_string()) && forms.contains(&"/papers/real/1".to_string()), "{forms:?}");
    for path in forms {
        assert_ne!(c.post_fields(&path, "").await.status(), 404, "a form posts to {path}");
    }
}

#[tokio::test]
async fn every_address_the_scripts_call_exists() {
    let (t, c, pages) = a_busy_student().await;
    let id = |start: &str| pages.iter().find_map(|page| page.strip_prefix(start)).unwrap();
    let wrong: i64 = sqlx::query_scalar("SELECT id FROM tries WHERE NOT is_right").fetch_one(&t.ctx.db).await.unwrap();
    for path in [
        format!("/api/attempts/{}/answers", id("/exam/")),
        format!("/api/attempts/{}/submit", id("/exam/")),
        format!("/api/practice/{}/answer", id("/practice/")),
        format!("/api/tries/{wrong}/reason"),
        "/api/papers/count".into(),
        "/api/papers".into(),
        "/api/theme".into(),
        "/api/keys".into(),
    ] {
        let status = c.post_json(&path, json!({ "unknown": 1 })).await.status();
        assert_eq!(status, 422, "{path}");
    }
}
