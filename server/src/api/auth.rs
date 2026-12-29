use axum::Json as Body;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;

use super::extract::{CurrentUser, Json};
use super::views::Session;
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::store::users;

#[derive(Deserialize)]
pub struct Credentials {
    username: String,
    password: String,
}

pub async fn login(
    State(app): State<AppState>,
    Json(credentials): Json<Credentials>,
) -> ApiResult<Body<Session>> {
    let user = users::find_by_username(&app.db.lock(), &credentials.username)?;
    let digest = user.as_ref().and_then(|user| user.password_digest.clone());
    let verified = app.passwords.verify(credentials.password, digest).await?;
    let user = user.filter(|_| verified).ok_or(ApiError::InvalidCredentials)?;
    Ok(Body(Session::start(&app, user)?))
}

/// Sessions are stateless: the client simply discards its token.
pub async fn logout(_: CurrentUser) -> StatusCode {
    StatusCode::NO_CONTENT
}
