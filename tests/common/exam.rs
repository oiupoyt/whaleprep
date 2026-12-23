use reqwest::Response;
use serde_json::{Value, json};

use super::{Client, TestApp, spawn};

/// The rules of the fixture's real paper.
pub const RULES: &str = r#"{"right":4,"wrong":-1,"num_wrong":-1,"num_max":null}"#;

/// A student part way into the fixture's real paper: the app, the student, the attempt and its first question.
pub async fn exam() -> (TestApp, Client, String, i64) {
    let t = spawn().await;
    let paper = t.paper(RULES, &t.bank_paper().await).await;
    let c = t.login("Asha").await;
    let a = c.start(&paper).await;
    (t, c, a, 1)
}

impl TestApp {
    pub async fn bank_paper(&self) -> Vec<i64> {
        sqlx::query_scalar("SELECT id FROM bank.questions WHERE paper_id=1 ORDER BY paper_ord").fetch_all(&self.ctx.db).await.unwrap()
    }

    /// A three-hour paper with these questions, in this order.
    pub async fn paper(&self, rules: &str, qids: &[i64]) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO papers(id,title,minutes,rules,share,created_at) VALUES(?,'Fixture <paper>',180,?,?,0)")
            .bind(&id)
            .bind(rules)
            .bind(&id)
            .execute(&self.ctx.db)
            .await
            .unwrap();
        for (ord, qid) in qids.iter().enumerate() {
            let insert = sqlx::query("INSERT INTO paper_questions(paper_id,qid,ord) VALUES(?,?,?)").bind(&id).bind(qid).bind(ord as i64);
            insert.execute(&self.ctx.db).await.unwrap();
        }
        id
    }

    async fn attempt<T>(&self, column: &'static str, attempt: &str) -> T
    where
        T: Send + Unpin + for<'r> sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
    {
        let sql = sqlx::AssertSqlSafe(format!("SELECT {column} FROM attempts WHERE id=?"));
        sqlx::query_scalar(sql).bind(attempt).fetch_one(&self.ctx.db).await.unwrap()
    }

    pub async fn deadline(&self, attempt: &str) -> i64 {
        self.attempt("deadline_at", attempt).await
    }

    pub async fn submitted_at(&self, attempt: &str) -> Option<i64> {
        self.attempt("submitted_at", attempt).await
    }

    pub async fn score(&self, attempt: &str) -> i64 {
        self.attempt("score", attempt).await
    }

    pub async fn max_score(&self, attempt: &str) -> i64 {
        self.attempt("max_score", attempt).await
    }

    pub async fn value(&self, attempt: &str, qid: i64) -> String {
        sqlx::query_scalar("SELECT value FROM answers WHERE attempt_id=? AND qid=?").bind(attempt).bind(qid).fetch_one(&self.ctx.db).await.unwrap()
    }

    pub async fn answered(&self, attempt: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM answers WHERE attempt_id=? AND value<>''").bind(attempt).fetch_one(&self.ctx.db).await.unwrap()
    }

    pub async fn correct(&self, qid: i64) -> String {
        sqlx::query_scalar("SELECT answer FROM bank.questions WHERE id=?").bind(qid).fetch_one(&self.ctx.db).await.unwrap()
    }

    pub async fn retries(&self) -> Vec<i64> {
        sqlx::query_scalar("SELECT qid FROM retries ORDER BY qid").fetch_all(&self.ctx.db).await.unwrap()
    }
}

/// The JSON a page gives its script.
pub fn script_data(page: &str, id: &str) -> Value {
    let start = page.split(&format!(r#"<script type="application/json" id="{id}">"#)).nth(1).unwrap_or_else(|| panic!("no {id}: {page}"));
    serde_json::from_str(start.split("</script>").next().unwrap()).unwrap()
}

pub fn item(qid: i64, seq: i64, value: &str) -> Value {
    json!({ "qid": qid, "seq": seq, "value": value, "marked": false, "ms": 1000 })
}

impl Client {
    pub async fn start(&self, paper: &str) -> String {
        let r = self.post(&format!("/papers/{paper}/start")).await;
        assert_eq!(r.status(), 303);
        r.headers()["location"].to_str().unwrap().strip_prefix("/exam/").unwrap().to_string()
    }

    pub async fn send(&self, attempt: &str, action: &str, items: &[Value]) -> Response {
        self.post_json(&format!("/api/attempts/{attempt}/{action}"), json!({ "items": items })).await
    }

    pub async fn save(&self, attempt: &str, qid: i64, seq: i64, value: &str) -> Value {
        let r = self.send(attempt, "answers", &[item(qid, seq, value)]).await;
        assert_eq!(r.status(), 200);
        r.json().await.unwrap()
    }

    pub async fn save_status(&self, attempt: &str, qid: i64, seq: i64, value: &str) -> u16 {
        self.send(attempt, "answers", &[item(qid, seq, value)]).await.status().as_u16()
    }

    pub async fn submit(&self, attempt: &str) -> Response {
        self.send(attempt, "submit", &[]).await
    }

    /// The JSON the exam page gives its script.
    pub async fn exam_data(&self, attempt: &str) -> Value {
        script_data(&self.page(&format!("/exam/{attempt}")).await, "exam-data")
    }

    pub async fn deadline(&self, attempt: &str) -> i64 {
        self.exam_data(attempt).await["deadline_at"].as_i64().unwrap()
    }
}
