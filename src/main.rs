use std::sync::Arc;

use whaleprep::App;
use whaleprep::config::Config;
use whaleprep::time::Clock;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "whaleprep=info,sqlx=warn".into()),
        )
        .init();

    let ctx = Arc::new(App::open(Config::from_env()?, Clock::default()).await?);
    let listener = tokio::net::TcpListener::bind(&ctx.cfg.addr).await?;
    tracing::info!("listening on {} as {}", ctx.cfg.addr, ctx.cfg.origin);
    tokio::spawn(whaleprep::attempts::keep_closing(ctx.clone()));
    axum::serve(listener, whaleprep::app(ctx)).await?;
    Ok(())
}
