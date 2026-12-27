use std::{env, error::Error, io};

use server::{KeyRefresh, McpUrl, SignIn, TrustedIssuer};
use sqlx::PgPool;
use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
};
use tracing_subscriber::EnvFilter;

const DEFAULT_ADDRESS: &str = "127.0.0.1:8080";

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let log_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,rmcp=warn"));
    tracing_subscriber::fmt().with_env_filter(log_filter).init();

    let database = env::var("DATABASE_URL").map_err(|_| "set DATABASE_URL")?;
    let pool = PgPool::connect(&database).await?;
    server::MIGRATOR.run(&pool).await?;

    let trusted = env::var("TRUSTED_ISSUERS").map_err(|_| "set TRUSTED_ISSUERS")?;
    let trusted: Vec<TrustedIssuer> = serde_json::from_str(&trusted)?;
    let mcp_url = env::var("MCP_URL").map_err(|_| "set MCP_URL")?;
    let sign_in = SignIn::new(trusted, McpUrl::new(&mcp_url)?, KeyRefresh::default())?;

    let address = env::var("LISTEN_ADDRESS").unwrap_or_else(|_| DEFAULT_ADDRESS.to_owned());
    let listener = TcpListener::bind(&address).await?;
    tracing::info!(address = %listener.local_addr()?, "listening");
    let mut terminate = signal(SignalKind::terminate())?;
    axum::serve(listener, server::router(pool, sign_in))
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupted() => {}
            }
        })
        .await?;
    Ok(())
}

async fn interrupted() -> io::Result<()> {
    tokio::signal::ctrl_c().await
}
