use reqwest::Response;
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use whaleprep::bank::{Kind, Question, questions};

use super::exam::item;
use super::{Client, TestApp, spawn};

pub async fn user() -> (TestApp, Client) {
    let t = spawn().await;
    let c = t.login("Asha").await;
    (t, c)
}

impl TestApp {
    /// Changes the bank the way a rebuild would. The app itself can only read it.
    pub async fn edit_bank(&self, sql: &str) {
        let mut conn = SqliteConnectOptions::new().filename(&self.ctx.cfg.bank_db).connect().await.unwrap();
        sqlx::raw_sql(AssertSqlSafe(sql.to_string())).execute(&mut conn).await.unwrap();
        conn.close().await.unwrap();
    }

    pub async fn qids(&self, paper: &str) -> Vec<i64> {
        sqlx::query_scalar("SELECT qid FROM paper_questions WHERE paper_id=? ORDER BY ord").bind(paper).fetch_all(&self.ctx.db).await.unwrap()
    }

    pub async fn paper_len(&self, paper: &str) -> usize {
        self.qids(paper).await.len()
    }

    pub async fn questions(&self, paper: &str) -> Vec<Question> {
        questions(&self.ctx.db, &self.qids(paper).await).await.unwrap()
    }

    pub async fn subjects(&self, paper: &str) -> Vec<String> {
        self.questions(paper).await.into_iter().map(|q| q.subject).collect()
    }

    pub async fn minutes(&self, paper: &str) -> i64 {
        sqlx::query_scalar("SELECT minutes FROM papers WHERE id=?").bind(paper).fetch_one(&self.ctx.db).await.unwrap()
    }

    pub async fn title(&self, paper: &str) -> String {
        sqlx::query_scalar("SELECT title FROM papers WHERE id=?").bind(paper).fetch_one(&self.ctx.db).await.unwrap()
    }

    pub async fn share_url(&self, paper: &str) -> String {
        let share: String = sqlx::query_scalar("SELECT share FROM papers WHERE id=?").bind(paper).fetch_one(&self.ctx.db).await.unwrap();
        format!("/s/{share}")
    }

    pub async fn paper_of(&self, attempt: &str) -> String {
        sqlx::query_scalar("SELECT paper_id FROM attempts WHERE id=?").bind(attempt).fetch_one(&self.ctx.db).await.unwrap()
    }
}

impl Client {
    pub async fn build_raw(&self, want: Value) -> Response {
        self.post_json("/api/papers", want).await
    }

    /// Builds a custom paper and gives its id.
    pub async fn build(&self, want: Value) -> String {
        let r = self.build_raw(want).await;
        let (status, body) = (r.status(), r.text().await.unwrap());
        assert_eq!(status, 200, "{body}");
        let url = serde_json::from_str::<Value>(&body).unwrap()["start_url"].as_str().unwrap().to_string();
        url.strip_prefix("/papers/").unwrap().strip_suffix("/start").unwrap().to_string()
    }

    pub async fn available(&self, want: Value) -> i64 {
        let r = self.post_json("/api/papers/count", want).await;
        assert_eq!(r.status(), 200);
        r.json::<Value>().await.unwrap()["available"].as_i64().unwrap()
    }

    /// Answers a paper of `count` questions and gives the questions.
    pub async fn try_some(&self, count: usize) -> Vec<i64> {
        let paper = self.build(json!({ "count": count })).await;
        let attempt = self.start(&paper).await;
        let data = self.exam_data(&attempt).await;
        let asked: Vec<(i64, bool)> =
            data["questions"].as_array().unwrap().iter().map(|q| (q["id"].as_i64().unwrap(), q["kind"] == json!(Kind::Mcq))).collect();
        let items: Vec<Value> = asked.iter().map(|(qid, mcq)| item(*qid, 1, if *mcq { "A" } else { "1" })).collect();
        assert_eq!(self.send(&attempt, "submit", &items).await.status(), 200);
        asked.into_iter().map(|(qid, _)| qid).collect()
    }

    pub async fn page(&self, path: &str) -> String {
        let r = self.get(path).await;
        assert_eq!(r.status(), 200, "{path}");
        r.text().await.unwrap()
    }

    /// Opens a real paper and gives the attempt.
    pub async fn sit_real(&self, bank_paper: i64) -> String {
        let r = self.post(&format!("/papers/real/{bank_paper}")).await;
        assert_eq!(r.status(), 303);
        r.headers()["location"].to_str().unwrap().strip_prefix("/exam/").unwrap().to_string()
    }
}
