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
    pub(crate) facts: Mutex<Option<Arc<bank::Facts>>>,
    writing: Arc<Mutex<()>>,
    pub(crate) limiter: Limiter,
    pub gate: web::busy::Gate,
}

pub type Ctx = Arc<App>;

impl App {
    pub async fn open(cfg: Config, clock: Clock) -> anyhow::Result<Self> {
        cfg.check()?;
        let db = db::open(&cfg).await?;
        let google = cfg.google_id.as_deref().zip(cfg.google_secret.as_deref()).map(|(id, secret)| Google::new(id, secret));
        if google.is_none() {
            tracing::warn!("nobody can sign in with Google: GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET must both be set");
        }
        let (assets, figures) = (Assets::load(&cfg.static_dir)?, Figures::new(&cfg.static_dir));
        Ok(Self { db, cfg, google, clock, assets, figures, front: OnceCell::new(), facts: Mutex::default(), writing: Arc::default(), limiter: Limiter::default(), gate: web::busy::Gate::default() })
    }

    /// Begins a change to the student database. It takes the write lock at once, so whatever is read
    /// stays true until the commit. Changes queue here in order, because SQLite's own lock is not fair
    /// and gives up after a few seconds.
    pub async fn write(&self) -> Result<db::Write, error::Error> {
        let turn = self.writing.clone().lock_owned().await;
        Ok(db::Write { tx: self.db.begin_with("BEGIN IMMEDIATE").await?, _turn: turn })
    }
}
