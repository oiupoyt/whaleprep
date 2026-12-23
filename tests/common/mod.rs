// Each test file compiles its own copy of this module and uses only part of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use reqwest::Response;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use whaleprep::config::Config;
use whaleprep::time::Clock;
use whaleprep::{App, Ctx};

/// A running copy of the app with its own databases, removed when dropped.
pub struct TestApp {
    pub ctx: Ctx,
    pub clock: Clock,
    /// Sends no cookies and does not follow redirects.
    pub http: reqwest::Client,
    dir: TempDir,
}

pub async fn spawn() -> TestApp {
    spawn_with(|_| {}).await
}

pub async fn spawn_with(change: impl FnOnce(&mut Config)) -> TestApp {
    let dir = TempDir::new();
    make_bank(&dir.path().join("bank.db")).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut cfg = config(dir.path(), &listener.local_addr().unwrap().to_string());

    change(&mut cfg);
    let clock = Clock::default();
    let ctx = Arc::new(App::open(cfg, clock.clone()).await.unwrap());
    let router = whaleprep::app(ctx.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    TestApp { ctx, clock, http, dir }
}

impl TestApp {
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.ctx.cfg.origin)
    }

    pub async fn get(&self, path: &str) -> Response {
        self.http.get(self.url(path)).send().await.unwrap()
    }

    /// Posts a form the way a page on this site would, with the Origin header a browser adds.
    pub async fn post_form(&self, path: &str, fields: &[(&str, &str)]) -> Response {
        self.http.post(self.url(path)).header("origin", &self.ctx.cfg.origin).form(fields).send().await.unwrap()
    }

    pub async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM main.{table}"))).fetch_one(&self.ctx.db).await.unwrap()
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
