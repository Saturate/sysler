mod api;
mod auth;
mod error;
mod identity;
mod mcp;
mod store;

pub use api::router;
pub use auth::{InvalidSignIn, KeyRefresh, McpUrl, SignIn, TrustedIssuer};
pub use store::{Store, StoreError};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
