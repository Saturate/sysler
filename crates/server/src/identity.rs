use axum::{
    extract::{FromRef, FromRequestParts},
    http::{header::AUTHORIZATION, request::Parts},
};
use domain::UserId;

use crate::{
    auth::{AuthError, Authenticator},
    error::ApiError,
    store::Store,
};

pub struct Reader(pub UserId);
pub struct Writer(pub UserId);

const READ: &str = "sysler:read";
const WRITE: &str = "sysler:write";

impl<S> FromRequestParts<S> for Reader
where
    S: Send + Sync,
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        signed_in(parts, state, READ).await.map(Self)
    }
}

impl<S> FromRequestParts<S> for Writer
where
    S: Send + Sync,
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        signed_in(parts, state, WRITE).await.map(Self)
    }
}

async fn signed_in<S>(parts: &Parts, state: &S, scope: &'static str) -> Result<UserId, ApiError>
where
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    let token = bearer_token(parts).ok_or(ApiError::SignInNeeded)?;
    let identity = Authenticator::from_ref(state)
        .identify(token)
        .await
        .map_err(|error| match error {
            AuthError::InvalidToken => ApiError::InvalidToken,
            AuthError::SignInUnavailable => ApiError::SignInUnavailable,
        })?;
    if !identity.may(scope) {
        return Err(ApiError::MissingScope(scope));
    }
    Ok(Store::from_ref(state).user_for(&identity).await?)
}

fn bearer_token(parts: &Parts) -> Option<&str> {
    let header = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = header.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(token)
}
