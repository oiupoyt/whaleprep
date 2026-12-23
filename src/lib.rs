pub mod assets;
pub mod attempts;
pub mod auth;
pub mod bank;
pub mod config;
pub mod db;
pub mod error;
pub mod figures;
pub mod google;
mod limit;
pub mod marking;
pub mod papers;
pub mod practice;
pub mod progress;
pub mod time;
pub mod web;

use std::sync::Arc;

use sqlx::SqlitePool;
use tokio::sync::{Mutex, OnceCell};

pub use web::app;

use assets::Assets;
use config::Config;
use figures::Figures;
use google::Google;
use limit::Limiter;
use time::Clock;

pub struct App {
    pub db: SqlitePool,
    pub cfg: Config,
    pub google: Option<Google>,
    pub clock: Clock,
    pub assets: Assets,
    pub figures: Figures,
    pub(crate) front: OnceCell<web::front::Front>,
    writing: Arc<Mutex<()>>,
    pub(crate) limiter: Limiter,
}

pub type Ctx = Arc<App>;

impl App {
    pub async fn open(cfg: Config, clock: Clock) -> anyhow::Result<Self> {
        cfg.check()?;
        let db = db::open(&cfg).await?;
        let google = cfg.google_id.as_deref().map(|id| {
            if cfg.google_secret.is_none() {
                tracing::warn!("GOOGLE_CLIENT_SECRET is unset: only the popup can sign students in");
            }
            Google::new(id, cfg.google_secret.as_deref().unwrap_or_default())
        });
        if google.is_none() {
            tracing::warn!("GOOGLE_CLIENT_ID is unset: nobody can sign in with Google");
        }
        let (assets, figures) = (Assets::load(&cfg.static_dir)?, Figures::new(&cfg.static_dir));
        Ok(Self { db, cfg, google, clock, assets, figures, front: OnceCell::new(), writing: Arc::default(), limiter: Limiter::default() })
    }

    /// Begins a change to the student database. It takes the write lock at once, so whatever is read
    /// stays true until the commit. Changes queue here in order, because SQLite's own lock is not fair
    /// and gives up after a few seconds.
    pub async fn write(&self) -> Result<db::Write, error::Error> {
        let turn = self.writing.clone().lock_owned().await;
        Ok(db::Write { tx: self.db.begin_with("BEGIN IMMEDIATE").await?, _turn: turn })
    }
}
