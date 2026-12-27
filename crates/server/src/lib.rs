mod api;
mod auth;
mod error;
mod identity;
mod store;

pub use api::router;
pub use auth::{Authenticator, KeyRefresh, TrustedIssuer, UntrustedIssuer};
pub use store::{Store, StoreError};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
