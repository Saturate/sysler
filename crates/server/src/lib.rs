mod api;
mod auth;
mod calendar_client;
mod calendar_fetcher;
mod calendar_link;
mod calendars;
mod error;
mod events;
mod identity;
mod logging;
mod mcp;
mod ntfy;
mod public_address;
mod reminders;
mod store;

pub use api::{api_description, router};
pub use auth::{InvalidSignIn, KeyRefresh, McpUrl, SignIn, TrustedIssuer};
pub use calendar_client::{CalendarClient, FetchSettings, Problem};
pub use calendar_fetcher::CalendarFetcher;
pub use calendar_link::{CalendarKey, CalendarLink, InvalidKey, InvalidLink, SealError};
pub use events::{Event, Found, InvalidPeriod, Moment, Period, ShownTo, read_events};
pub use logging::start_logging;
pub use ntfy::{InvalidNtfy, Ntfy};
pub use public_address::is_public;
pub use reminders::Reminders;
pub use store::{Everything, ImportError, Store, StoreError};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
