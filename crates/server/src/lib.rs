mod api;
mod auth;
mod calendar_link;
mod calendars;
mod error;
mod identity;
mod mcp;
mod ntfy;
mod reminders;
mod store;

pub use api::router;
pub use auth::{InvalidSignIn, KeyRefresh, McpUrl, SignIn, TrustedIssuer};
pub use calendar_link::{CalendarKey, CalendarLink, InvalidKey, InvalidLink, SealError};
pub use ntfy::{InvalidNtfy, Ntfy};
pub use reminders::Reminders;
pub use store::{Store, StoreError};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
