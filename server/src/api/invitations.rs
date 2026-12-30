use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::auth::Session;
use super::extract::Json;
use super::validation::Field;
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{InvalidPassword, NewPassword};
use crate::services::accounts;

const PASSWORD: Field = Field { key: "password", label: "Hasło" };
const CONFIRMATION: Field = Field { key: "password_confirmation", label: "Powtórz hasło" };

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/invitations/{token}", get(show))
        .route("/invitations/{token}/accept", post(accept))
}

#[derive(Serialize)]
pub struct InvitationInfo {
    username: String,
}

async fn show(
    State(app): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Json<InvitationInfo>> {
    let user = accounts::invited_user(&app.db.lock(), &app.tokens, &token)?;
    Ok(Json(InvitationInfo { username: user.username }))
}

#[derive(Deserialize)]
pub struct Acceptance {
    #[serde(default)]
    password: String,
    password_confirmation: Option<String>,
}

impl Acceptance {
    fn into_password(self) -> ApiResult<NewPassword> {
        if self.password_confirmation.is_some_and(|confirmation| confirmation != self.password) {
            return Err(ApiError::invalid(CONFIRMATION, "musi być taki sam jak w Hasło"));
        }
        NewPassword::new(self.password).map_err(|error| {
            let problem = match error {
                InvalidPassword::Blank => "nie może być puste".to_owned(),
                InvalidPassword::TooShort { min } => {
                    format!("jest za krótkie (przynajmniej {min} znaków)")
                }
            };
            ApiError::invalid(PASSWORD, problem)
        })
    }
}

/// Sets the invited user's password and signs them in.
async fn accept(
    State(app): State<AppState>,
    Path(token): Path<String>,
    Json(acceptance): Json<Acceptance>,
) -> ApiResult<Json<Session>> {
    accounts::invited_user(&app.db.lock(), &app.tokens, &token)?;
    let password = acceptance.into_password()?;
    let digest = app.passwords.hash(password).await?;
    // Checks the invitation again: it may have been used while hashing.
    let user =
        accounts::accept_invitation(&mut app.db.lock(), &app.tokens, &token, &digest, Utc::now())?;
    Ok(Json(Session::start(&app, user)?))
}
