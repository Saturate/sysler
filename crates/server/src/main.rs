use std::{
    env,
    error::Error,
    future::{self, IntoFuture},
    io::{self, BufWriter, Read, Write},
    time::Duration,
};

use jiff::Timestamp;
use server::{
    CalendarClient, CalendarFetcher, CalendarKey, Everything, KeyRefresh, McpUrl, Ntfy,
    OutsideSettings, Reminders, SignIn, TrustedIssuer,
};
use sqlx::PgPool;
use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
    task::JoinError,
};
use tracing_subscriber::EnvFilter;

const LOOK_FOR_CALENDARS_EVERY: Duration = Duration::from_secs(10);
const LOOK_FOR_REMINDERS_EVERY: Duration = Duration::from_secs(10);
const DEFAULT_ADDRESS: &str = "127.0.0.1:8080";

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let log_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let command = env::args().nth(1);
    match command.as_deref() {
        None => {
            server::start_logging(log_filter, io::stdout);
            serve().await
        }
        Some("export") => {
            server::start_logging(log_filter, io::stderr);
            export().await
        }
        Some("import") => {
            server::start_logging(log_filter, io::stderr);
            import().await
        }
        Some("openapi") => {
            io::stdout().write_all(server::api_description()?.as_bytes())?;
            Ok(())
        }
        Some(_) => Err(
            "use `server`, `server export > file`, `server import < file` or `server openapi`"
                .into(),
        ),
    }
}

async fn database() -> Result<PgPool, Box<dyn Error>> {
    let url = env::var("DATABASE_URL").map_err(|_| "set DATABASE_URL")?;
    let pool = PgPool::connect(&url).await?;
    server::MIGRATOR.run(&pool).await?;
    Ok(pool)
}

async fn export() -> Result<(), Box<dyn Error>> {
    let everything = Everything::export(&database().await?).await?;
    let mut file = BufWriter::new(io::stdout().lock());
    everything.write(&mut file)?;
    file.flush()?;
    tracing::info!("exported everything except calendars and reminder topics");
    Ok(())
}

async fn import() -> Result<(), Box<dyn Error>> {
    let mut file = Vec::new();
    io::stdin().lock().read_to_end(&mut file)?;
    let everything = Everything::read(&file).map_err(|error| error.to_string())?;
    let imported = everything
        .import(&database().await?, Timestamp::now())
        .await;
    imported.map_err(|error| error.to_string())?;
    tracing::info!(
        "imported. Calendars have to be added again, and everyone has a new reminder topic"
    );
    Ok(())
}

async fn serve() -> Result<(), Box<dyn Error>> {
    let pool = database().await?;

    let trusted = env::var("TRUSTED_ISSUERS").map_err(|_| "set TRUSTED_ISSUERS")?;
    let trusted: Vec<TrustedIssuer> = serde_json::from_str(&trusted)?;
    let mcp_url = env::var("MCP_URL").map_err(|_| "set MCP_URL")?;
    let sign_in = SignIn::new(trusted, McpUrl::new(&mcp_url)?, KeyRefresh::default())?;

    let calendar_key = env::var("CALENDAR_KEY").map_err(|_| "set CALENDAR_KEY")?;
    let calendar_key = CalendarKey::new(&calendar_key)?;

    let address = env::var("LISTEN_ADDRESS").unwrap_or_else(|_| DEFAULT_ADDRESS.to_owned());
    let listener = TcpListener::bind(&address).await?;
    tracing::info!(address = %listener.local_addr()?, "listening");
    let mut terminate = signal(SignalKind::terminate())?;
    let ntfy = ntfy_from_environment()?;
    let client = CalendarClient::new(OutsideSettings::default())?;
    let fetcher = CalendarFetcher::new(pool.clone(), calendar_key.clone(), client);
    let fetching = tokio::spawn(fetcher.run(LOOK_FOR_CALENDARS_EVERY));
    let reminding = keep_reminding(pool.clone(), ntfy.clone());
    let serving = axum::serve(listener, server::router(pool, sign_in, ntfy, calendar_key))
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupted() => {}
            }
        });
    tokio::select! {
        served = serving.into_future() => Ok(served?),
        _ = fetching => Err("the calendar fetching stopped".into()),
        _ = reminding => Err("the reminders stopped".into()),
    }
}

fn ntfy_from_environment() -> Result<Option<Ntfy>, Box<dyn Error>> {
    let Ok(url) = env::var("NTFY_URL") else {
        tracing::warn!("NTFY_URL is not set, so no reminders are sent");
        return Ok(None);
    };
    Ok(Some(Ntfy::new(&url, env::var("NTFY_TOKEN").ok())?))
}

async fn keep_reminding(pool: PgPool, ntfy: Option<Ntfy>) -> Result<(), JoinError> {
    match ntfy {
        Some(ntfy) => tokio::spawn(Reminders::new(pool, ntfy).run(LOOK_FOR_REMINDERS_EVERY)).await,
        None => future::pending().await,
    }
}

async fn interrupted() -> io::Result<()> {
    tokio::signal::ctrl_c().await
}
