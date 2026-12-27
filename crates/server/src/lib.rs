mod api;
mod auth;
mod error;
mod identity;
mod mcp;
mod ntfy;
mod reminders;
mod store;

pub use api::router;
pub use auth::{InvalidSignIn, KeyRefresh, McpUrl, SignIn, TrustedIssuer};
pub use ntfy::{InvalidNtfy, Ntfy};
pub use reminders::Reminders;
pub use store::{Store, StoreError};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
