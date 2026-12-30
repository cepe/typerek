use std::collections::HashMap;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, patch, post};
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, InPool, Json};
use super::headers::base_url;
use super::matches::ProfileMatch;
use super::validation::Field;
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Bet, InvalidUsername, User, Username};
use crate::services::{accounts, pools};
use crate::store::{answers, matches, participations, users};

pub const USERNAME: Field = Field { key: "username", label: "Login" };

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/{id}", get(show).delete(delete))
        .route("/users/{id}/fin", patch(set_fin))
        .route("/users/{id}/resend-invitation", post(resend_invitation))
}

/// A user as shown on the admin list.
#[derive(Serialize)]
pub struct UserView {
    id: i64,
    username: String,
    admin: bool,
    active: bool,
    /// Whether they have settled up for the pool; `None` if they do not take part in it.
    fin: Option<bool>,
    invited_by: Option<String>,
}

impl UserView {
    pub fn new(user: User, fin: Option<bool>, invited_by: Option<String>) -> Self {
        Self {
            id: user.id,
            username: user.username,
            admin: user.admin,
            active: user.active,
            fin,
            invited_by,
        }
    }

    pub fn load(conn: &Connection, pool_id: Option<i64>, user: User) -> rusqlite::Result<Self> {
        let inviter = user.invited_by_id.map(|id| users::find(conn, id)).transpose()?.flatten();
        let participation =
            pool_id.map(|id| participations::find(conn, id, user.id)).transpose()?.flatten();
        Ok(Self::new(user, participation.map(|p| p.fin), inviter.map(|inviter| inviter.username)))
    }
}

async fn list(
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

async fn create(
    State(app): State<AppState>,
    Admin(admin): Admin,
    pool: Option<InPool>,
    headers: HeaderMap,
    Json(new): Json<NewUser>,
) -> ApiResult<(StatusCode, Json<Invitation>)> {
    let username = Username::new(&new.username)
        .map_err(|error| ApiError::invalid(USERNAME, username_problem(&error)))?;
    let user = accounts::invite(&mut app.db.lock(), &username, &admin)?;
    Ok((StatusCode::CREATED, Json(invitation(&app, pool, user, &headers)?)))
}

fn username_problem(error: &InvalidUsername) -> &'static str {
    match error {
        InvalidUsername::Blank => "nie może być puste",
        InvalidUsername::TooLong => "jest za długie (maksymalnie 255 znaków)",
    }
}

/// Also serves as a password reset for users who are already active.
async fn resend_invitation(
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
async fn show(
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

async fn delete(State(app): State<AppState>, _: Admin, Id(id): Id) -> ApiResult<StatusCode> {
    accounts::delete(&mut app.db.lock(), id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct FinRequest {
    fin: bool,
}

async fn set_fin(
    State(app): State<AppState>,
    _: Admin,
    InPool(pool): InPool,
    Id(id): Id,
    Json(request): Json<FinRequest>,
) -> ApiResult<Json<UserView>> {
    let mut conn = app.db.lock();
    let user = pools::set_fin(&mut conn, &pool, id, request.fin)?;
    Ok(Json(UserView::load(&conn, Some(pool.id), user)?))
}
