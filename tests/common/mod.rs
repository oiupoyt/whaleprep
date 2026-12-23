// Each test file compiles its own copy of this module and uses only part of it.
#![allow(dead_code)]

pub mod exam;
pub mod google;
pub mod learn;
pub mod papers;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use reqwest::Response;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use serde_json::json;
use whaleprep::config::Config;
use whaleprep::time::Clock;
use whaleprep::{App, Ctx};

/// A running copy of the app with its own databases, removed when dropped.
pub struct TestApp {
    pub ctx: Ctx,
    pub clock: Clock,
    /// Sends no cookies and does not follow redirects.
    pub http: reqwest::Client,
    base: String,
    dir: Arc<TempDir>,
}

pub async fn spawn() -> TestApp {
    spawn_with(|_| {}).await
}

/// Google sign-in with fixture keys and a stand-in for Google's token address.
pub async fn spawn_with_google() -> TestApp {
    let token_url = google::stand_in().await;
    start(|_| {}, |app| app.google = Some(google::fixture(&token_url))).await
}

pub async fn spawn_with(change: impl FnOnce(&mut Config)) -> TestApp {
    start(change, |_| {}).await
}

pub async fn start(change: impl FnOnce(&mut Config), change_app: impl FnOnce(&mut App)) -> TestApp {
    let dir = TempDir::new();
    make_bank(&dir.path().join("bank.db")).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let mut cfg = config(dir.path(), &addr);

    change(&mut cfg);
    let clock = Clock::default();
    let mut app = App::open(cfg, clock.clone()).await.unwrap();
    change_app(&mut app);
    let ctx = Arc::new(app);
    let router = whaleprep::app(ctx.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    TestApp { ctx, clock, http, base: format!("http://{addr}"), dir: Arc::new(dir) }
}

impl TestApp {
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub async fn get(&self, path: &str) -> Response {
        self.http.get(self.url(path)).send().await.unwrap()
    }

    /// Posts a form the way a page on this site would, with the Origin header a browser adds.
    pub async fn post_form(&self, path: &str, fields: &[(&str, &str)]) -> Response {
        self.http.post(self.url(path)).header("origin", &self.ctx.cfg.origin).form(fields).send().await.unwrap()
    }

    pub async fn post_json(&self, path: &str, body: serde_json::Value) -> Response {
        self.http.post(self.url(path)).header("origin", &self.ctx.cfg.origin).json(&body).send().await.unwrap()
    }

    /// Signing in twice with one name gives two sessions of the same student.
    pub async fn login(&self, name: &str) -> Client {
        let r = self.post_json("/test-login", json!({ "name": name })).await;
        assert_eq!(r.status(), 204);
        self.with_cookie(&set_cookie(&r, "wp").expect("a session cookie"))
    }

    /// A browser that sends exactly this Cookie header.
    pub fn with_cookie(&self, cookie: &str) -> Client {
        Client { ctx: self.ctx.clone(), http: self.http.clone(), base: self.base.clone(), cookie: cookie.into(), dir: self.dir.clone() }
    }

    pub async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM main.{table}"))).fetch_one(&self.ctx.db).await.unwrap()
    }
}

/// The `name=value` part of a cookie the response sets.
pub fn set_cookie(r: &Response, name: &str) -> Option<String> {
    let all = r.headers().get_all("set-cookie").iter().map(|v| v.to_str().unwrap());
    all.map(|c| c.split(';').next().unwrap()).find(|c| c.starts_with(&format!("{name}="))).map(Into::into)
}

pub struct Client {
    ctx: Ctx,
    http: reqwest::Client,
    base: String,
    cookie: String,
    /// Keeps the databases in place for a test that lets go of its `TestApp`.
    dir: Arc<TempDir>,
}

impl Client {
    pub fn cookie(&self) -> String {
        self.cookie.clone()
    }

    pub async fn get(&self, path: &str) -> Response {
        self.http.get(format!("{}{path}", self.base)).header("cookie", &self.cookie).send().await.unwrap()
    }

    pub async fn post_json(&self, path: &str, body: serde_json::Value) -> Response {
        let request = self.http.post(format!("{}{path}", self.base)).header("cookie", &self.cookie);
        request.header("origin", &self.ctx.cfg.origin).json(&body).send().await.unwrap()
    }

    pub async fn post(&self, path: &str) -> Response {
        let request = self.http.post(format!("{}{path}", self.base)).header("cookie", &self.cookie);
        request.header("origin", &self.ctx.cfg.origin).send().await.unwrap()
    }

    /// Leaves one row in every table that belongs to a student. Task 7 can do this through the app.
    pub async fn finish_a_practice(&self) {
        let user: String = sqlx::query_scalar("SELECT user_id FROM sessions").fetch_one(&self.ctx.db).await.unwrap();
        for sql in [
            "INSERT INTO practice(id,user_id,source,qids,created_at,finished_at) VALUES('p',?,'unit:1','[1]',0,1)",
            "INSERT INTO tries(user_id,qid,unit_id,value,is_right,marks,ms,at,practice_id) VALUES(?,1,1,'B',0,-1,900,1,'p')",
            "INSERT INTO retries(user_id,qid,due_day,last_day) VALUES(?,1,1,0)",
            "INSERT INTO start_units(user_id,unit_id) VALUES(?,1)",
            "INSERT INTO papers(id,owner_id,title,minutes,rules,share,created_at) VALUES('paper',?,'Mine',30,'{}','share',0)",
            "INSERT INTO attempts(id,paper_id,user_id,started_at,deadline_at) VALUES('a','paper',?,0,1)",
        ] {
            sqlx::query(sql).bind(&user).execute(&self.ctx.db).await.unwrap();
        }
        sqlx::query("INSERT INTO answers(attempt_id,qid) VALUES('a',1)").execute(&self.ctx.db).await.unwrap();
    }
}

pub fn config(dir: &Path, addr: &str) -> Config {
    Config {
        addr: addr.into(),
        app_db: dir.join("app.db"),
        bank_db: dir.join("bank.db"),
        static_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("static"),
        origin: format!("http://{addr}"),
        google_id: None,
        google_secret: None,
        test_login: true,
        stats_origin: None,
    }
}

pub async fn make_bank(path: &Path) {
    let mut conn = SqliteConnectOptions::new().filename(path).create_if_missing(true).connect().await.unwrap();
    sqlx::raw_sql(include_str!("bank.sql")).execute(&mut conn).await.unwrap();
    conn.close().await.unwrap();
}

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        // The odd characters check that database paths are escaped when the bank is attached.
        let dir = std::env::temp_dir().join(format!("whaleprep test 50% #{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
