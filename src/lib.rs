pub mod attempts;
pub mod auth;
pub mod bank;
pub mod config;
pub mod db;
pub mod error;
pub mod google;
pub mod marking;
pub mod papers;
pub mod practice;
pub mod progress;
pub mod time;
pub mod web;

use std::sync::Arc;

use sqlx::SqlitePool;
use tokio::sync::OnceCell;

pub use web::app;

use config::Config;
use google::Google;
use time::Clock;

pub struct App {
    pub db: SqlitePool,
    pub cfg: Config,
    pub google: Option<Google>,
    pub clock: Clock,
    pub(crate) front: OnceCell<web::front::Front>,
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
        Ok(Self { db, cfg, google, clock, front: OnceCell::new() })
    }
}
