use std::time::Instant;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::extract::{ClientAddress, CurrentUser, Json};
use super::me::CurrentUserView;
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::User;
use crate::store::users;

/// A fresh session, returned after signing in or accepting an invitation.
#[derive(Serialize)]
pub struct Session {
    token: String,
    user: CurrentUserView,
}

impl Session {
    pub fn start(app: &App, user: User) -> ApiResult<Self> {
        Ok(Self {
            token: app.tokens.issue_access(&user, Utc::now())?,
            user: CurrentUserView::new(app, user),
        })
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/auth/login", post(login)).route("/auth/logout", post(logout))
}

#[derive(Deserialize)]
pub struct Credentials {
    username: String,
    password: String,
}

async fn login(
    State(app): State<AppState>,
    ClientAddress(client): ClientAddress,
    Json(credentials): Json<Credentials>,
) -> ApiResult<Json<Session>> {
    if !app.login_throttle.attempt(client, Instant::now()) {
        return Err(ApiError::TooManyAttempts);
    }
    let user = users::find_by_username(&app.db.lock(), credentials.username.trim())?;
    let digest = user.as_ref().and_then(|user| user.password_digest.clone());
    let verified = app.passwords.verify(credentials.password, digest).await?;
    let user = user.filter(|_| verified).ok_or(ApiError::InvalidCredentials)?;
    app.login_throttle.succeeded(client);
    Ok(Json(Session::start(&app, user)?))
}

/// Sessions are stateless: the client simply discards its token.
async fn logout(_: CurrentUser) -> StatusCode {
    StatusCode::NO_CONTENT
}
