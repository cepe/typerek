use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};

use super::ApiResult;
use super::auth::Session;
use super::extract::Json;
use super::validation::{Field, ValidationErrors};
use crate::app::AppState;
use crate::services::accounts;

const PASSWORD: Field = Field { key: "password", label: "Hasło" };
const CONFIRMATION: Field = Field { key: "password_confirmation", label: "Powtórz hasło" };
const MIN_PASSWORD_LENGTH: usize = 6;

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
    fn validate(&self) -> ApiResult<()> {
        let mut errors = ValidationErrors::default();
        if self.password_confirmation.as_ref().is_some_and(|c| *c != self.password) {
            errors.add(CONFIRMATION, "musi być taki sam jak w Hasło");
        }
        errors.require_present(PASSWORD, &self.password);
        if self.password.chars().count() < MIN_PASSWORD_LENGTH {
            errors.add(
                PASSWORD,
                format!("jest za krótkie (przynajmniej {MIN_PASSWORD_LENGTH} znaków)"),
            );
        }
        errors.into_result()
    }
}

/// Sets the invited user's password and signs them in.
async fn accept(
    State(app): State<AppState>,
    Path(token): Path<String>,
    Json(acceptance): Json<Acceptance>,
) -> ApiResult<Json<Session>> {
    accounts::invited_user(&app.db.lock(), &app.tokens, &token)?;
    acceptance.validate()?;
    let digest = app.passwords.hash(acceptance.password).await?;
    // Checks the invitation again: it may have been used while hashing.
    let user = accounts::accept_invitation(&mut app.db.lock(), &app.tokens, &token, &digest)?;
    Ok(Json(Session::start(&app, user)?))
}
