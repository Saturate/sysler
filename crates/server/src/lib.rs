mod api;
mod error;
mod identity;
mod store;

pub use api::router;
pub use store::{Store, StoreError};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
