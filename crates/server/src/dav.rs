use axum::{
    Router,
    extract::{FromRef, FromRequestParts},
    http::{
        StatusCode,
        header::{RETRY_AFTER, WWW_AUTHENTICATE},
        request::Parts,
    },
    response::{IntoResponse, Response},
    routing::get,
};
use domain::UserId;

use crate::{
    app_passwords::{AppPasswords, NotOpened},
    basic_sign_in::typed_in,
};

const HOME: &str = "/dav/";

struct CalendarApp {
    #[expect(dead_code, reason = "the calendars themselves come next")]
    user: UserId,
}

enum DavError {
    SignInNeeded,
    Wait(u64),
    Internal,
}

pub fn routes(app_passwords: AppPasswords) -> Router {
    Router::new()
        .route(HOME, get(explain))
        .with_state(app_passwords)
}

async fn explain(_: CalendarApp) -> &'static str {
    "This address is for calendar apps.\n"
}

impl<S> FromRequestParts<S> for CalendarApp
where
    S: Send + Sync,
    AppPasswords: FromRef<S>,
{
    type Rejection = DavError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, DavError> {
        let typed = typed_in(&parts.headers).ok_or(DavError::SignInNeeded)?;
        let user = AppPasswords::from_ref(state).open(&typed).await?;
        Ok(Self { user })
    }
}

impl From<NotOpened> for DavError {
    fn from(error: NotOpened) -> Self {
        match error {
            NotOpened::Wrong => Self::SignInNeeded,
            NotOpened::Wait(time) => Self::Wait(time.as_secs() + 1),
            NotOpened::Database(error) => {
                tracing::error!(%error, "database error");
                Self::Internal
            }
        }
    }
}

impl IntoResponse for DavError {
    fn into_response(self) -> Response {
        match self {
            Self::SignInNeeded => (
                StatusCode::UNAUTHORIZED,
                [(WWW_AUTHENTICATE, r#"Basic realm="Sysler", charset="UTF-8""#)],
                "use an app password from Sysler's settings\n",
            )
                .into_response(),
            Self::Wait(seconds) => (
                StatusCode::TOO_MANY_REQUESTS,
                [(RETRY_AFTER, seconds.to_string())],
                "too many wrong passwords\n",
            )
                .into_response(),
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
}
