use std::collections::HashMap;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, InPool, Json};
use super::headers::base_url;
use super::validation::{Field, ValidationErrors};
use super::views::{ProfileMatch, UserView};
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Bet, User};
use crate::store::{answers, matches, participations, users};

const USERNAME: Field = Field { key: "username", label: "Login" };

pub async fn index(
    State(app): State<AppState>,
    _: Admin,
    pool: Option<InPool>,
) -> ApiResult<Json<Vec<UserView>>> {
    let conn = app.db.lock();
    let users = users::all(&conn)?;
    let participations = match pool {
        Some(InPool(pool)) => participations::of_pool(&conn, pool.id)?,
        None => Vec::new(),
    };
    let fin: HashMap<i64, bool> = participations.iter().map(|p| (p.user_id, p.fin)).collect();
    let names: HashMap<i64, String> =
        users.iter().map(|user| (user.id, user.username.clone())).collect();
    let views = users
        .into_iter()
        .map(|user| {
            let inviter = user.invited_by_id.and_then(|id| names.get(&id).cloned());
            let fin = fin.get(&user.id).copied();
            UserView::new(user, fin, inviter)
        })
        .collect();
    Ok(Json(views))
}

/// An invited user and the link that lets them set a password.
#[derive(Serialize)]
pub struct Invitation {
    user: UserView,
    token: String,
    url: String,
}

fn invitation(
    app: &AppState,
    pool: Option<InPool>,
    user: User,
    headers: &HeaderMap,
) -> ApiResult<Invitation> {
    let token = app.tokens.issue_invitation(&user, Utc::now())?;
    Ok(Invitation {
        url: format!("{}/invitations/{token}", base_url(&app.config, headers)),
        user: UserView::load(&app.db.lock(), pool.map(|InPool(pool)| pool.id), user)?,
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
    pool: Option<InPool>,
    headers: HeaderMap,
    Json(new): Json<NewUser>,
) -> ApiResult<(StatusCode, Json<Invitation>)> {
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
    Ok((StatusCode::CREATED, Json(invitation(&app, pool, user, &headers)?)))
}

/// Also serves as a password reset for users who are already active.
pub async fn resend_invitation(
    State(app): State<AppState>,
    _: Admin,
    pool: Option<InPool>,
    Id(id): Id,
    headers: HeaderMap,
) -> ApiResult<Json<Invitation>> {
    let user = users::find(&app.db.lock(), id)?.ok_or(ApiError::NotFound)?;
    Ok(Json(invitation(&app, pool, user, &headers)?))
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

/// A user's bets in the pool on the matches that have already started.
pub async fn show(
    State(app): State<AppState>,
    _: CurrentUser,
    InPool(pool): InPool,
    Id(id): Id,
) -> ApiResult<Json<Profile>> {
    let conn = app.db.lock();
    let user = users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    let username = participations::find(&conn, pool.id, id)?.map_or(user.username, |p| p.username);
    let matches = matches::of_tournament(&conn, pool.tournament_id)?;
    let bets: HashMap<i64, Bet> =
        answers::of_user(&conn, pool.id, id)?.into_iter().map(|a| (a.match_id, a.bet)).collect();
    let accuracy = matches.iter().filter_map(|game| game.payout(*bets.get(&game.id)?)).count();
    Ok(Json(Profile {
        user: ProfileOwner { id: user.id, username, accuracy },
        started_matches: ProfileMatch::list(matches, Utc::now(), |game| {
            bets.get(&game.id).copied()
        }),
    }))
}

/// Deletes a user who never placed a bet; the others belong to the history.
pub async fn destroy(State(app): State<AppState>, _: Admin, Id(id): Id) -> ApiResult<StatusCode> {
    let conn = app.db.lock();
    users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    if answers::any_of_user(&conn, id)? {
        return Err(ApiError::Unprocessable("Nie można usunąć gracza, który ma typy.".to_owned()));
    }
    users::delete(&conn, id)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Marks the user as settled up for the pool, adding them to it if needed, or takes that
/// back, removing them again unless they have placed a bet.
pub async fn toggle_fin(
    State(app): State<AppState>,
    _: Admin,
    InPool(pool): InPool,
    Id(id): Id,
) -> ApiResult<Json<UserView>> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    let user = users::find(&tx, id)?.ok_or(ApiError::NotFound)?;
    let fin = participations::find(&tx, pool.id, id)?.is_some_and(|p| p.fin);
    if fin && answers::of_user(&tx, pool.id, id)?.is_empty() {
        participations::leave(&tx, pool.id, id)?;
    } else {
        participations::join(&tx, pool.id, id)?;
        participations::set_fin(&tx, pool.id, id, !fin)?;
    }
    let view = UserView::load(&tx, Some(pool.id), user)?;
    tx.commit()?;
    Ok(Json(view))
}
