use axum::{
    Json,
    extract::rejection::{JsonRejection, PathRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::Refusal;
use serde::Serialize;
use utoipa::ToSchema;

use crate::store::StoreError;

#[derive(Debug)]
pub enum ApiError {
    Unauthorized,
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
        let fault =
            |status, fault, message: &str| (status, ErrorCode::Fault(fault), message.to_owned());
        let (status, error, message) = match self {
            Self::Unauthorized => fault(
                StatusCode::UNAUTHORIZED,
                Fault::Unauthorized,
                "sign in first",
            ),
            Self::Invalid { status, message } => fault(status, Fault::InvalidRequest, &message),
            Self::Busy => fault(
                StatusCode::SERVICE_UNAVAILABLE,
                Fault::Busy,
                "too many changes at once, send it again",
            ),
            Self::Internal => fault(
                StatusCode::INTERNAL_SERVER_ERROR,
                Fault::Internal,
                "something went wrong",
            ),
            Self::Refused(refusal) => (
                status_for(refusal),
                ErrorCode::Refused(refusal),
                refusal.to_string(),
            ),
        };
        (status, Json(ErrorBody { error, message })).into_response()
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
        | Refusal::TaskIsDone
        | Refusal::TaskInTrash
        | Refusal::OutsideCalendar
        | Refusal::NothingToUndo
        | Refusal::ChangedSince => StatusCode::CONFLICT,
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
