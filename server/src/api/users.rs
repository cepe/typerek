use std::collections::HashMap;

use axum::Json as Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, Json};
use super::headers::base_url;
use super::validation::{Field, ValidationErrors};
use super::views::{ProfileMatch, UserView};
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Bet, Points, User};
use crate::store::{answers, matches, users};

const USERNAME: Field = Field { key: "username", label: "Login" };

pub async fn index(State(app): State<AppState>, _: Admin) -> ApiResult<Body<Vec<UserView>>> {
    let users = users::all(&app.db.lock())?;
    let names: HashMap<i64, String> =
        users.iter().map(|user| (user.id, user.username.clone())).collect();
    let views = users
        .into_iter()
        .map(|user| {
            let inviter = user.invited_by_id.and_then(|id| names.get(&id).cloned());
            UserView::new(user, inviter)
        })
        .collect();
    Ok(Body(views))
}

/// An invited user and the link that lets them set a password.
#[derive(Serialize)]
pub struct Invitation {
    user: UserView,
    token: String,
    url: String,
}

fn invitation(app: &AppState, user: User, headers: &HeaderMap) -> ApiResult<Invitation> {
    let token = app.tokens.issue_invitation(&user, Utc::now())?;
    Ok(Invitation {
        url: format!("{}/invitations/{token}", base_url(headers)),
        user: UserView::load(&app.db.lock(), user)?,
        token,
    })
}

#[derive(Deserialize)]
pub struct NewUser {
    #[serde(default)]
    username: String,
}

pub async fn create(
    State(app): State<AppState>,
    Admin(admin): Admin,
    headers: HeaderMap,
    Json(new): Json<NewUser>,
) -> ApiResult<(StatusCode, Body<Invitation>)> {
    let mut errors = ValidationErrors::default();
    errors.require_text(USERNAME, &new.username);
    let user = {
        let conn = app.db.lock();
        if users::find_by_username(&conn, &new.username)?.is_some() {
            errors.add(USERNAME, "zostało już zajęte");
        }
        errors.into_result()?;
        users::invite(&conn, &new.username, Some(admin.id))?
    };
    Ok((StatusCode::CREATED, Body(invitation(&app, user, &headers)?)))
}

/// Also serves as a password reset for users who are already active.
pub async fn resend_invitation(
    State(app): State<AppState>,
    _: Admin,
    Id(id): Id,
    headers: HeaderMap,
) -> ApiResult<Body<Invitation>> {
    let user = users::find(&app.db.lock(), id)?.ok_or(ApiError::NotFound)?;
    Ok(Body(invitation(&app, user, &headers)?))
}

#[derive(Serialize)]
pub struct Profile {
    user: ProfileOwner,
    started_matches: Vec<ProfileMatch>,
}

#[derive(Serialize)]
struct ProfileOwner {
    id: i64,
    username: String,
    accuracy: usize,
}

/// A participant's bets on the matches that have already started.
pub async fn show(
    State(app): State<AppState>,
    _: CurrentUser,
    Id(id): Id,
) -> ApiResult<Body<Profile>> {
    let conn = app.db.lock();
    let user = users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    let matches = matches::all(&conn)?;
    let bets: HashMap<i64, Bet> =
        answers::of_user(&conn, id)?.into_iter().map(|a| (a.match_id, a.bet)).collect();
    let accuracy = matches
        .iter()
        .filter_map(|game| game.payout(*bets.get(&game.id)?))
        .filter(|&points| points > Points::ZERO)
        .count();
    Ok(Body(Profile {
        user: ProfileOwner { id: user.id, username: user.username, accuracy },
        started_matches: ProfileMatch::list(matches, Utc::now(), |game| {
            bets.get(&game.id).copied()
        }),
    }))
}

pub async fn destroy(State(app): State<AppState>, _: Admin, Id(id): Id) -> ApiResult<StatusCode> {
    let conn = app.db.lock();
    users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    users::delete(&conn, id)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn toggle_fin(
    State(app): State<AppState>,
    _: Admin,
    Id(id): Id,
) -> ApiResult<Body<UserView>> {
    let conn = app.db.lock();
    let mut user = users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    user.fin = !user.fin;
    users::set_fin(&conn, id, user.fin)?;
    Ok(Body(UserView::load(&conn, user)?))
}
