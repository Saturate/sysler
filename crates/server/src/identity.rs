use axum::{extract::FromRequestParts, http::request::Parts};
use domain::UserId;

use crate::error::ApiError;

pub struct Caller(pub UserId);

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        development_user(parts)
            .map(Self)
            .ok_or(ApiError::Unauthorized)
    }
}

#[cfg(debug_assertions)]
fn development_user(parts: &Parts) -> Option<UserId> {
    let id = parts.headers.get("x-dev-user")?.to_str().ok()?;
    Some(UserId::from(id.parse::<uuid::Uuid>().ok()?))
}

#[cfg(not(debug_assertions))]
fn development_user(_: &Parts) -> Option<UserId> {
    None
}
