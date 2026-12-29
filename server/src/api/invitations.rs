use axum::Json as Body;
use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};

use super::extract::Json;
use super::validation::{Field, ValidationErrors};
use super::views::Session;
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::User;
use crate::store::users;

const PASSWORD: Field = Field { key: "password", label: "Hasło" };
const CONFIRMATION: Field = Field { key: "password_confirmation", label: "Powtórz hasło" };
const MIN_PASSWORD_LENGTH: usize = 6;

fn invited_user(app: &App, token: &str) -> ApiResult<User> {
    app.tokens
        .verify_invitation(token, |id| users::find(&app.db.lock(), id))?
        .ok_or(ApiError::InvalidInvitation)
}

#[derive(Serialize)]
pub struct InvitationInfo {
    username: String,
}

pub async fn show(
    State(app): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Body<InvitationInfo>> {
    let user = invited_user(&app, &token)?;
    Ok(Body(InvitationInfo { username: user.username }))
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
        if self.password.trim().is_empty() {
            errors.add(PASSWORD, "nie może być puste");
        }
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
pub async fn accept(
    State(app): State<AppState>,
    Path(token): Path<String>,
    Json(acceptance): Json<Acceptance>,
) -> ApiResult<Body<Session>> {
    invited_user(&app, &token)?;
    acceptance.validate()?;
    let digest = app.passwords.hash(acceptance.password).await?;
    // Checked again: the invitation may have been used while hashing.
    let user = invited_user(&app, &token)?;
    let user = users::activate(&app.db.lock(), user.id, &digest)?;
    Ok(Body(Session::start(&app, user)?))
}
