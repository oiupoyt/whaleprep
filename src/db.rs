use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use reqwest::Url;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{ConnectOptions, Connection, Sqlite, SqlitePool, Transaction};
use tokio::sync::OwnedMutexGuard;

use crate::config::Config;

/// Opens the student database, creating it if needed, with the question bank attached read-only as `bank`.
pub async fn open(cfg: &Config) -> anyhow::Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(&cfg.app_db)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5))
        // Deleted rows are overwritten, not only unlinked.
        .pragma("secure_delete", "ON");
    let bank: Arc<str> = read_only_uri(cfg)?.into();

    // The pool retries a failing after_connect until it times out, so find a bad bank here first.
    let mut conn = options.connect().await.with_context(|| format!("cannot open {}", cfg.app_db.display()))?;
    check_bank(&mut conn, &bank).await.with_context(|| format!("cannot use the question bank {}", cfg.bank_db.display()))?;
    conn.close().await?;

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .after_connect(move |conn, _| {
            let bank = bank.clone();
            Box::pin(async move { attach(conn, &bank).await })
        })
        .connect_with(options)
        .await?;
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}

/// A change in progress, undone unless it is committed.
pub struct Write {
    pub(crate) tx: Transaction<'static, Sqlite>,
    pub(crate) _turn: OwnedMutexGuard<()>,
}

impl Write {
    pub async fn commit(self) -> sqlx::Result<()> {
        self.tx.commit().await
    }
}

impl Deref for Write {
    type Target = SqliteConnection;

    fn deref(&self) -> &SqliteConnection {
        &self.tx
    }
}

impl DerefMut for Write {
    fn deref_mut(&mut self) -> &mut SqliteConnection {
        &mut self.tx
    }
}

/// SQLite creates a missing file on ATTACH unless the address says read-only.
fn read_only_uri(cfg: &Config) -> anyhow::Result<String> {
    let path = std::path::absolute(&cfg.bank_db)?;
    let mut url = Url::from_file_path(&path).map_err(|()| anyhow::anyhow!("not a usable path: {}", path.display()))?;
    url.set_query(Some("mode=ro"));
    Ok(url.into())
}

async fn attach(conn: &mut SqliteConnection, bank: &str) -> sqlx::Result<()> {
    sqlx::query("ATTACH DATABASE ? AS bank").bind(bank).execute(conn).await?;
    Ok(())
}

async fn check_bank(conn: &mut SqliteConnection, bank: &str) -> anyhow::Result<()> {
    attach(conn, bank).await?;
    let any: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM bank.questions)").fetch_one(conn).await?;
    anyhow::ensure!(any, "it has no questions");
    Ok(())
}
