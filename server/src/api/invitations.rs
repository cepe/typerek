use axum::extract::{Path, State};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::Json;
use super::validation::{Field, ValidationErrors};
use super::views::Session;
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::User;
use crate::store::{participations, pools, users};

const PASSWORD: Field = Field { key: "password", label: "Hasło" };
const CONFIRMATION: Field = Field { key: "password_confirmation", label: "Powtórz hasło" };
const MIN_PASSWORD_LENGTH: usize = 6;

fn invited_user(app: &App, conn: &Connection, token: &str) -> ApiResult<User> {
    app.tokens
        .verify_invitation(token, |id| users::find(conn, id))?
        .ok_or(ApiError::InvalidInvitation)
}

#[derive(Serialize)]
pub struct InvitationInfo {
    username: String,
}

pub async fn show(
    State(app): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Json<InvitationInfo>> {
    let user = invited_user(&app, &app.db.lock(), &token)?;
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

/// Sets the invited user's password and signs them in. New users join the newest pool;
/// for active ones this is just a password reset.
pub async fn accept(
    State(app): State<AppState>,
    Path(token): Path<String>,
    Json(acceptance): Json<Acceptance>,
) -> ApiResult<Json<Session>> {
    invited_user(&app, &app.db.lock(), &token)?;
    acceptance.validate()?;
    let digest = app.passwords.hash(acceptance.password).await?;
    let user = {
        let mut conn = app.db.lock();
        let tx = conn.transaction()?;
        // Checked again: the invitation may have been used while hashing.
        let invited = invited_user(&app, &tx, &token)?;
        let user = users::activate(&tx, invited.id, &digest)?;
        if !invited.active
            && let Some(pool) = pools::newest(&tx)?
        {
            participations::join(&tx, pool.id, user.id)?;
        }
        tx.commit()?;
        user
    };
    Ok(Json(Session::start(&app, user)?))
}
