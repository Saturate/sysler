use axum::{
    extract::{FromRef, FromRequestParts},
    http::{HeaderMap, header::AUTHORIZATION, request::Parts},
};
use domain::{Action, UserId};

use crate::{
    auth::{AuthError, Authenticator, Identity, PictureNews, Profile},
    error::ApiError,
    store::{Store, StoreError},
};

pub struct Reader(pub UserId);
pub struct Writer(pub SignedIn);
pub struct Viewer(pub SignedIn);

#[derive(Debug, Clone, Copy)]
pub struct CalendarUser {
    pub user: UserId,
    may_share: bool,
}

pub const READ: &str = "sysler:read";
pub const WRITE: &str = "sysler:write";
pub const SHARE: &str = "sysler:share";
pub const CALENDAR: &str = "sysler:calendar";

impl<S> FromRequestParts<S> for Reader
where
    S: Send + Sync,
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        signed_in(parts, state, &[READ])
            .await
            .map(|caller| Self(caller.user))
    }
}

impl<S> FromRequestParts<S> for Viewer
where
    S: Send + Sync,
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        signed_in(parts, state, &[READ]).await.map(Self)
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
        signed_in(parts, state, &[WRITE, SHARE]).await.map(Self)
    }
}

impl<S> FromRequestParts<S> for CalendarUser
where
    S: Send + Sync,
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        signed_in(parts, state, &[CALENDAR]).await?.calendar_user()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SignedIn {
    pub user: UserId,
    may_read: bool,
    may_write: bool,
    may_share: bool,
    may_use_calendars: bool,
}

impl CalendarUser {
    pub fn check_may_share(&self) -> Result<(), ApiError> {
        require(self.may_share, SHARE)
    }
}

impl SignedIn {
    pub fn check_may_share(&self) -> Result<(), ApiError> {
        require(self.may_share, SHARE)
    }

    pub fn check_may_make_app_passwords(&self) -> Result<(), ApiError> {
        require(self.may_read, READ)?;
        require(self.may_write, WRITE)?;
        require(self.may_use_calendars, CALENDAR)
    }

    pub fn check_may_write(&self) -> Result<(), ApiError> {
        require(self.may_write, WRITE)
    }

    pub fn calendar_user(&self) -> Result<CalendarUser, ApiError> {
        require(self.may_use_calendars, CALENDAR)?;
        Ok(CalendarUser {
            user: self.user,
            may_share: self.may_share,
        })
    }

    pub fn check_may_submit(&self, action: &Action) -> Result<(), ApiError> {
        if action.changes_access() {
            self.check_may_share()
        } else {
            self.check_may_write()
        }
    }
}

fn require(is_allowed: bool, scope: &'static str) -> Result<(), ApiError> {
    if is_allowed {
        Ok(())
    } else {
        Err(ApiError::MissingScope(scope))
    }
}

async fn signed_in<S>(
    parts: &Parts,
    state: &S,
    any_of: &[&'static str],
) -> Result<SignedIn, ApiError>
where
    Store: FromRef<S>,
    Authenticator: FromRef<S>,
{
    let (authenticator, store) = (Authenticator::from_ref(state), Store::from_ref(state));
    sign_in(&authenticator, &store, &parts.headers, any_of).await
}

pub async fn sign_in(
    authenticator: &Authenticator,
    store: &Store,
    headers: &HeaderMap,
    any_of: &[&'static str],
) -> Result<SignedIn, ApiError> {
    let token = bearer_token(headers).ok_or(ApiError::SignInNeeded)?;
    let identity = authenticator
        .identify(token)
        .await
        .map_err(|error| match error {
            AuthError::InvalidToken => ApiError::InvalidToken,
            AuthError::SignInUnavailable => ApiError::SignInUnavailable,
        })?;
    if !any_of.iter().any(|scope| identity.may(scope)) {
        let missing = any_of.first().copied().unwrap_or(READ);
        return Err(ApiError::MissingScope(missing));
    }
    let user = store.user_for(&identity).await?;
    if authenticator.is_time_to_ask_about(&identity).await {
        learn_who_it_is(authenticator, store, user, &identity, token);
    }
    Ok(SignedIn {
        user,
        may_read: identity.may(READ),
        may_write: identity.may(WRITE),
        may_share: identity.may(SHARE),
        may_use_calendars: identity.may(CALENDAR),
    })
}

fn learn_who_it_is(
    authenticator: &Authenticator,
    store: &Store,
    user: UserId,
    identity: &Identity,
    token: &str,
) {
    let (authenticator, store) = (authenticator.clone(), store.clone());
    let (identity, token) = (identity.clone(), token.to_owned());
    tokio::spawn(async move {
        let Some(profile) = authenticator.profile(&identity, &token).await else {
            return;
        };
        if let Err(error) = keep(&authenticator, &store, user, profile, &token).await {
            tracing::warn!(?error, "cannot keep the name and picture of a person");
        }
    });
}

async fn keep(
    authenticator: &Authenticator,
    store: &Store,
    of: UserId,
    Profile { name, picture }: Profile,
    token: &str,
) -> Result<(), StoreError> {
    if let Some(name) = name {
        store.keep_full_name(of, &name).await?;
    }
    match picture {
        PictureNews::NotForThisApp => Ok(()),
        PictureNews::None => store.forget_picture(of).await,
        PictureNews::At(address) => {
            let source = address.to_string();
            if store.has_picture_from(of, &source).await? {
                return Ok(());
            }
            match authenticator.picture(address, token).await {
                Some(picture) => store.keep_picture(of, &source, &picture).await,
                None => Ok(()),
            }
        }
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let header = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = header.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(token)
}
