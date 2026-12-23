use reqwest::Response;
use serde_json::{Value, json};
use whaleprep::bank::{Kind, questions};

use super::exam::script_data;
use super::papers::user;
use super::{Client, TestApp};

/// A student in a session of ten from unit 1: the app, the student, the session and its first MCQ.
pub async fn practice() -> (TestApp, Client, String, i64) {
    let (t, c) = user().await;
    let p = c.practise("unit=1").await;
    let questions = c.session(&p).await["questions"].clone();
    let q = questions.as_array().unwrap().iter().find(|q| q["kind"] == "mcq").unwrap()["id"].as_i64().unwrap();
    (t, c, p, q)
}

/// A student who has just got one question wrong.
pub async fn wrong_answer() -> (TestApp, Client, i64) {
    let (t, c, p, q) = practice().await;
    let wrong = t.wrong(q).await;
    assert_eq!(c.answer(&p, q, &wrong).await["right"], false);
    (t, c, q)
}

impl TestApp {
    pub fn next_day(&self, days: i64) {
        self.clock.advance(days * 86_400_000);
    }

    pub async fn wrong(&self, qid: i64) -> String {
        let q = questions(&self.ctx.db, &[qid]).await.unwrap().remove(0);
        let options = if q.kind == Kind::Mcq { ["A", "B"] } else { ["1", "2"] };
        options.into_iter().find(|o| Some(*o) != q.answer.as_deref()).unwrap().into()
    }

    /// Adds tries at one unit directly, all at the same moment.
    pub async fn tried(&self, name: &str, unit: i64, results: &[bool], at: i64) {
        for right in results {
            sqlx::query("INSERT INTO tries(user_id,qid,unit_id,value,is_right,marks,ms,at) SELECT id,?,?,'A',?,?,0,? FROM users WHERE name=?")
                .bind((unit - 1) * 25 + 1)
                .bind(unit)
                .bind(right)
                .bind(if *right { 4 } else { -1 })
                .bind(at)
                .bind(name)
                .execute(&self.ctx.db)
                .await
                .unwrap();
        }
    }
}

impl Client {
    pub async fn post_fields(&self, path: &str, body: &str) -> Response {
        let request = self.http.post(format!("{}{path}", self.base)).header("cookie", &self.cookie).header("origin", &self.ctx.cfg.origin);
        request.header("content-type", "application/x-www-form-urlencoded").body(body.to_string()).send().await.unwrap()
    }

    /// Sends text that claims to be JSON.
    pub async fn post_text(&self, path: &str, body: &str) -> Response {
        let request = self.http.post(format!("{}{path}", self.base)).header("cookie", &self.cookie).header("origin", &self.ctx.cfg.origin);
        request.header("content-type", "application/json").body(body.to_string()).send().await.unwrap()
    }

    /// Starts a session with the form a page would send, and gives its id.
    pub async fn practise(&self, form: &str) -> String {
        let r = self.post_fields("/practice", form).await;
        assert_eq!(r.status(), 303, "{form}");
        r.headers()["location"].to_str().unwrap().strip_prefix("/practice/").unwrap().to_string()
    }

    pub async fn session(&self, practice: &str) -> Value {
        script_data(&self.page(&format!("/practice/{practice}")).await, "practice-data")
    }

    pub async fn session_ids(&self, practice: &str) -> Vec<i64> {
        self.session(practice).await["questions"].as_array().unwrap().iter().map(|q| q["id"].as_i64().unwrap()).collect()
    }

    pub async fn answer_raw(&self, practice: &str, qid: i64, value: &str) -> Response {
        self.post_json(&format!("/api/practice/{practice}/answer"), json!({ "qid": qid, "value": value, "ms": 1500 })).await
    }

    pub async fn answer(&self, practice: &str, qid: i64, value: &str) -> Value {
        let r = self.answer_raw(practice, qid, value).await;
        assert_eq!(r.status(), 200);
        r.json().await.unwrap()
    }

    pub async fn answer_status(&self, practice: &str, qid: i64, value: &str) -> u16 {
        self.answer_raw(practice, qid, value).await.status().as_u16()
    }

    /// Does a whole session, the first `right` questions right and the others wrong, and gives its questions.
    pub async fn sit(&self, form: &str, right: usize) -> Vec<i64> {
        let p = self.practise(form).await;
        let ids = self.session_ids(&p).await;
        for (n, q) in ids.iter().enumerate() {
            let correct = self.right(*q).await;
            let value = match correct.as_str() {
                _ if n < right => correct,
                "A" => "B".into(),
                letter if letter.len() == 1 => "A".into(),
                _ => "1".into(),
            };
            assert_eq!(self.answer(&p, *q, &value).await["right"], n < right);
        }
        ids
    }

    pub async fn me(&self) -> Value {
        self.get("/api/me").await.json().await.unwrap()
    }

    pub async fn due(&self) -> i64 {
        self.me().await["due"].as_i64().unwrap()
    }

    async fn right(&self, qid: i64) -> String {
        sqlx::query_scalar("SELECT answer FROM bank.questions WHERE id=?").bind(qid).fetch_one(&self.ctx.db).await.unwrap()
    }

    pub async fn retry_right(&self, qid: i64) -> Value {
        let p = self.practise("source=retry").await;
        self.answer(&p, qid, &self.right(qid).await).await
    }

    /// Answers one question in a session made only of it.
    pub async fn answer_in_new_practice(&self, qid: i64, right: bool) -> Value {
        assert!(right);
        let id = uuid::Uuid::new_v4().to_string();
        let insert = sqlx::query("INSERT INTO practice(id,user_id,source,qids,created_at) SELECT ?,user_id,'unit:1',?,0 FROM sessions LIMIT 1");
        insert.bind(&id).bind(format!("[{qid}]")).execute(&self.ctx.db).await.unwrap();
        self.answer(&id, qid, &self.right(qid).await).await
    }

    pub async fn voyage(&self) -> Value {
        script_data(&self.page("/").await, "voyage-data")
    }

    pub async fn island(&self, unit: i64) -> Value {
        let data = self.voyage().await;
        data["islands"].as_array().unwrap().iter().find(|i| i["unit_id"] == unit).cloned().unwrap_or(Value::Null)
    }
}
