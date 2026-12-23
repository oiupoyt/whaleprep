pub mod bank;
pub mod config;
pub mod db;
pub mod error;
pub mod google;
pub mod time;
pub mod web;

use std::sync::Arc;

use sqlx::SqlitePool;

pub use web::app;

use config::Config;
use google::Google;
use time::Clock;

pub struct App {
    pub db: SqlitePool,
    pub cfg: Config,
    pub google: Option<Google>,
    pub clock: Clock,
}

pub type Ctx = Arc<App>;

impl App {
    pub async fn open(cfg: Config, clock: Clock) -> anyhow::Result<Self> {
        cfg.check()?;
        let db = db::open(&cfg).await?;
        let google = cfg.google_id.as_deref().map(|id| {
            if cfg.google_secret.is_none() {
                tracing::warn!("GOOGLE_CLIENT_SECRET is unset: the popup works, the full-page fallback does not");
            }
            Google::new(id, cfg.google_secret.as_deref().unwrap_or_default())
        });
        if google.is_none() {
            tracing::warn!("GOOGLE_CLIENT_ID is unset: nobody can sign in with Google");
        }
        Ok(Self { db, cfg, google, clock })
    }

    pub fn page(&self) -> web::Page<'_> {
        web::Page { stats_origin: self.cfg.stats_origin.as_deref() }
    }
}
