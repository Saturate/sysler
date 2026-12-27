use axum::{
    extract::{FromRef, FromRequestParts},
    http::{HeaderMap, header::AUTHORIZATION, request::Parts},
};
use domain::UserId;

use crate::{
    auth::{AuthError, Authenticator},
    error::ApiError,
    store::Store,
};

pub struct Reader(pub UserId);
pub struct Writer(pub UserId);

pub const READ: &str = "sysler:read";
pub const WRITE: &str = "sysler:write";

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

#[derive(Debug, Clone, Copy)]
pub struct SignedIn {
    pub user: UserId,
    pub may_write: bool,
}

async fn signed_in<S>(parts: &Parts, state: &S, scope: &'static str) -> Result<UserId, ApiError>
where
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    let (authenticator, store) = (Authenticator::from_ref(state), Store::from_ref(state));
    let caller = sign_in(&authenticator, &store, &parts.headers, scope).await?;
    Ok(caller.user)
}

pub async fn sign_in(
    authenticator: &Authenticator,
    store: &Store,
    headers: &HeaderMap,
    scope: &'static str,
) -> Result<SignedIn, ApiError> {
    let token = bearer_token(headers).ok_or(ApiError::SignInNeeded)?;
    let identity = authenticator
        .identify(token)
        .await
        .map_err(|error| match error {
            AuthError::InvalidToken => ApiError::InvalidToken,
            AuthError::SignInUnavailable => ApiError::SignInUnavailable,
        })?;
    if !identity.may(scope) {
        return Err(ApiError::MissingScope(scope));
    }
    Ok(SignedIn {
        user: store.user_for(&identity).await?,
        may_write: identity.may(WRITE),
    })
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let header = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = header.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(token)
}
