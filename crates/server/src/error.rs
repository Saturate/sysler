use axum::{
    Json,
    extract::rejection::{JsonRejection, PathRejection, QueryRejection},
    http::{StatusCode, header::WWW_AUTHENTICATE},
    response::{IntoResponse, Response},
};
use domain::Refusal;
use serde::Serialize;
use utoipa::ToSchema;

use crate::{calendar_link::SealError, events::InvalidPeriod, store::StoreError};

#[derive(Debug)]
pub enum ApiError {
    SignInNeeded,
    InvalidToken,
    MissingScope(&'static str),
    SignInUnavailable,
    Invalid { status: StatusCode, message: String },
    Refused(Refusal),
    Busy,
    Internal,
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    error: ErrorCode,
    message: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum Fault {
    Unauthorized,
    MissingScope,
    SignInUnavailable,
    InvalidRequest,
    Busy,
    Internal,
}

#[derive(Serialize, ToSchema)]
#[serde(untagged)]
enum ErrorCode {
    Refused(Refusal),
    Fault(Fault),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let challenge = self.challenge().map(|value| [(WWW_AUTHENTICATE, value)]);
        let body = ErrorBody {
            error: self.code(),
            message: self.message(),
        };
        (self.status(), challenge, Json(body)).into_response()
    }
}

impl ApiError {
    pub fn invalid(message: &str) -> Self {
        Self::Invalid {
            status: StatusCode::BAD_REQUEST,
            message: message.to_owned(),
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::SignInNeeded | Self::InvalidToken => StatusCode::UNAUTHORIZED,
            Self::MissingScope(_) => StatusCode::FORBIDDEN,
            Self::SignInUnavailable | Self::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Self::Invalid { status, .. } => *status,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Refused(refusal) => status_for(*refusal),
        }
    }

    fn code(&self) -> ErrorCode {
        ErrorCode::Fault(match self {
            Self::SignInNeeded | Self::InvalidToken => Fault::Unauthorized,
            Self::MissingScope(_) => Fault::MissingScope,
            Self::SignInUnavailable => Fault::SignInUnavailable,
            Self::Invalid { .. } => Fault::InvalidRequest,
            Self::Busy => Fault::Busy,
            Self::Internal => Fault::Internal,
            Self::Refused(refusal) => return ErrorCode::Refused(*refusal),
        })
    }

    pub fn message(&self) -> String {
        match self {
            Self::SignInNeeded => "sign in first".to_owned(),
            Self::InvalidToken => "the access token is not valid".to_owned(),
            Self::MissingScope(scope) => format!("the access token needs the scope {scope}"),
            Self::SignInUnavailable => {
                "the sign-in server cannot be reached, try again soon".to_owned()
            }
            Self::Invalid { message, .. } => message.clone(),
            Self::Busy => "too many changes at once, send it again".to_owned(),
            Self::Internal => "something went wrong".to_owned(),
            Self::Refused(refusal) => refusal.to_string(),
        }
    }

    fn challenge(&self) -> Option<String> {
        match self {
            Self::SignInNeeded => Some("Bearer".to_owned()),
            Self::InvalidToken => Some(r#"Bearer error="invalid_token""#.to_owned()),
            Self::MissingScope(scope) => Some(format!(
                r#"Bearer error="insufficient_scope", scope="{scope}""#
            )),
            _ => None,
        }
    }
}

fn status_for(refusal: Refusal) -> StatusCode {
    match refusal {
        Refusal::NotFound => StatusCode::NOT_FOUND,
        Refusal::NotAllowed => StatusCode::FORBIDDEN,
        Refusal::LastOwner
        | Refusal::IdTaken
        | Refusal::ActionIdReused
        | Refusal::RepeatNeedsDueDate
        | Refusal::ReminderNeedsDueDate
        | Refusal::TurnsNeedRepeat
        | Refusal::CannotTakeTurns
        | Refusal::TaskIsDone
        | Refusal::TaskInTrash
        | Refusal::OutsideCalendar
        | Refusal::NothingToUndo
        | Refusal::ChangedSince
        | Refusal::UnknownPerson
        | Refusal::NotAMember => StatusCode::CONFLICT,
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Refused(refusal) => Self::Refused(refusal),
            StoreError::Busy => Self::Busy,
            StoreError::Database(error) => {
                tracing::error!(%error, "database error");
                Self::Internal
            }
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        StoreError::Database(error).into()
    }
}

impl From<SealError> for ApiError {
    fn from(error: SealError) -> Self {
        tracing::error!(%error, "calendar link error");
        Self::Internal
    }
}

impl From<InvalidPeriod> for ApiError {
    fn from(error: InvalidPeriod) -> Self {
        Self::invalid(&error.to_string())
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self::Invalid {
            status: rejection.status(),
            message: rejection.body_text(),
        }
    }
}

impl From<PathRejection> for ApiError {
    fn from(rejection: PathRejection) -> Self {
        Self::Invalid {
            status: rejection.status(),
            message: rejection.body_text(),
        }
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self::Invalid {
            status: rejection.status(),
            message: rejection.body_text(),
        }
    }
}
