use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use thiserror::Error;

use super::validation::{Field, ValidationErrors};
use crate::betting::BettingError;

pub type ApiResult<T> = Result<T, ApiError>;

/// Every way a request can fail. Rendered as `{ "error": { code, message, fields? } }`.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("Wymagane uwierzytelnienie")]
    Unauthorized,
    #[error("Niepoprawny login lub hasło")]
    InvalidCredentials,
    #[error("Brak uprawnień")]
    Forbidden,
    #[error("Nie znaleziono zasobu")]
    NotFound,
    #[error("Nieprawidłowy lub wygasły token")]
    InvalidInvitation,
    #[error("Nieprawidłowe dane żądania")]
    BadRequest(#[from] JsonRejection),
    #[error("{0}")]
    Unprocessable(String),
    #[error("{0}")]
    Validation(ValidationErrors),
    #[error("Wystąpił błąd serwera")]
    Internal(#[source] anyhow::Error),
}

#[derive(Serialize)]
struct Body<'a> {
    error: Details<'a>,
}

#[derive(Serialize)]
struct Details<'a> {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fields: Option<&'a ValidationErrors>,
}

impl ApiError {
    /// A required field was left out.
    pub fn blank(field: Field) -> Self {
        let mut errors = ValidationErrors::default();
        errors.require_present(field, "");
        Self::Validation(errors)
    }

    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::InvalidCredentials => (StatusCode::UNAUTHORIZED, "invalid_credentials"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::InvalidInvitation => (StatusCode::NOT_FOUND, "invalid_token"),
            Self::BadRequest(rejection) => (rejection.status(), "bad_request"),
            Self::Unprocessable(_) => (StatusCode::UNPROCESSABLE_ENTITY, "unprocessable"),
            Self::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if let Self::Internal(error) = &self {
            tracing::error!(error = format!("{error:#}"), "request failed");
        }
        let (status, code) = self.status_and_code();
        let fields = match &self {
            Self::Validation(errors) => Some(errors),
            _ => None,
        };
        let error = Details { code, message: self.to_string(), fields };
        (status, Json(Body { error })).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Internal(error.into())
    }
}

impl From<jsonwebtoken::errors::Error> for ApiError {
    fn from(error: jsonwebtoken::errors::Error) -> Self {
        Self::Internal(error.into())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        Self::Internal(error)
    }
}

impl From<BettingError> for ApiError {
    fn from(error: BettingError) -> Self {
        match error {
            BettingError::MatchNotFound => Self::NotFound,
            BettingError::Database(error) => error.into(),
            rejected => Self::Unprocessable(rejected.to_string()),
        }
    }
}
