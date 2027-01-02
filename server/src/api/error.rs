use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use thiserror::Error;

use super::validation::{Field, ValidationErrors};
use super::{pools, users};
use crate::services;

pub type ApiResult<T> = Result<T, ApiError>;

/// Every way a request can fail. Rendered as `{ "error": { code, message, fields? } }`.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("Wymagane uwierzytelnienie")]
    Unauthorized,
    #[error("Niepoprawny login lub hasło")]
    InvalidCredentials,
    #[error("Za dużo nieudanych prób logowania. Spróbuj ponownie za kilka minut.")]
    TooManyAttempts,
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
    /// A single field has an unacceptable value.
    pub fn invalid(field: Field, message: impl Into<String>) -> Self {
        let mut errors = ValidationErrors::default();
        errors.add(field, message);
        Self::Validation(errors)
    }

    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::InvalidCredentials => (StatusCode::UNAUTHORIZED, "invalid_credentials"),
            Self::TooManyAttempts => (StatusCode::TOO_MANY_REQUESTS, "too_many_attempts"),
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

impl From<services::Error> for ApiError {
    fn from(error: services::Error) -> Self {
        use services::Error;
        let refused = |message: &str| Self::Unprocessable(message.to_owned());
        match error {
            Error::NotFound => Self::NotFound,
            Error::InvalidInvitation => Self::InvalidInvitation,
            Error::MatchStarted => refused("Mecz już się rozpoczął."),
            Error::MatchNotStarted => refused("Mecz jeszcze się nie rozpoczął."),
            Error::MatchFinished => refused("Mecz ma już wynik końcowy."),
            Error::BetLocked => refused("Typ jest zablokowany."),
            Error::NoBet => refused("Najpierw zatypuj mecz."),
            Error::NotActivated => refused("Gracz musi najpierw ustawić hasło."),
            Error::NotInPool => refused("Typować i płacić mogą tylko gracze tej ligi."),
            Error::PoolOver => refused("Ten turniej już się skończył."),
            Error::UserHasBets => refused("Nie można usunąć gracza, który ma typy."),
            Error::PoolHasBets => refused("Nie można usunąć turnieju, w którym ktoś już typował."),
            Error::SameAccount => refused("Wybierz dwa różne konta."),
            Error::BothAdmins => refused("Nie można połączyć dwóch kont administratorów."),
            Error::PlayedTogether(pool) => Self::Unprocessable(format!(
                "Oba konta typowały w tej samej lidze ({}), więc to dwie różne osoby.",
                pool.title()
            )),
            Error::PlanOutdated => refused("Konta zmieniły się w międzyczasie. Spróbuj ponownie."),
            Error::NameTakenSince(username) => Self::Unprocessable(format!(
                "Login {username} należy już do kogoś innego, więc nie można cofnąć połączenia."
            )),
            Error::UsernameTaken => Self::invalid(users::USERNAME, "zostało już zajęte"),
            Error::PoolExists => Self::invalid(pools::TOURNAMENT, "już istnieje"),
            Error::Database(error) => error.into(),
        }
    }
}
