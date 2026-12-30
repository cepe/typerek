use std::collections::{HashMap, HashSet};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, patch, post, put};
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, InPool, Inviter, Json};
use super::headers::base_url;
use super::matches::ProfileMatch;
use super::validation::Field;
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Bet, InvalidUsername, Player, Pool, User, Username};
use crate::services::pools::{self, RoleChanges};
use crate::services::{accounts, membership};
use crate::store::{self, answers, matches, participations, pool_invitations, roles, users};

pub const USERNAME: Field = Field { key: "username", label: "Login" };

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/{id}", get(show).delete(delete))
        .route("/users/{id}/fin", patch(set_fin))
        .route("/users/{id}/invitation", post(invite).delete(withdraw))
        .route("/users/invite-players", post(invite_players))
        .route("/users/invitation-links", post(invitation_links))
        .route("/users/{id}/roles", put(change_roles))
        .route("/users/{id}/resend-invitation", post(resend_invitation))
}

/// A user as shown to those who invite people.
#[derive(Serialize)]
pub struct UserView {
    id: i64,
    username: String,
    admin: bool,
    active: bool,
    /// Whether they have settled up for the pool; `None` if they do not take part in it.
    fin: Option<bool>,
    /// Whether they have an invitation to the pool to answer.
    invited: bool,
    /// Whether they were given the right to invite people to the pool.
    inviter: bool,
    /// Whether they were given the right to manage the matches of its tournament.
    scorekeeper: bool,
    invited_by: Option<String>,
}

/// What the list says about users in connection with a pool, by their ids.
#[derive(Default)]
struct PoolRecords {
    fin: HashMap<i64, bool>,
    invited: HashSet<i64>,
    inviters: HashSet<i64>,
    scorekeepers: HashSet<i64>,
}

impl PoolRecords {
    /// Empty without a pool.
    fn load(conn: &Connection, pool: Option<&Pool>) -> rusqlite::Result<Self> {
        let Some(pool) = pool else { return Ok(Self::default()) };
        let participations = participations::of_pool(conn, pool.id)?;
        Ok(Self {
            fin: participations.into_iter().map(|p| (p.user_id, p.fin)).collect(),
            invited: pool_invitations::of_pool(conn, pool.id)?,
            inviters: roles::inviters(conn, pool.id)?,
            scorekeepers: roles::scorekeepers(conn, pool.tournament_id)?,
        })
    }
}

impl UserView {
    fn new(user: User, records: &PoolRecords, invited_by: Option<String>) -> Self {
        Self {
            fin: records.fin.get(&user.id).copied(),
            invited: records.invited.contains(&user.id),
            inviter: records.inviters.contains(&user.id),
            scorekeeper: records.scorekeepers.contains(&user.id),
            id: user.id,
            username: user.username,
            admin: user.admin,
            active: user.active,
            invited_by,
        }
    }

    fn load(conn: &Connection, pool: Option<&Pool>, user: User) -> rusqlite::Result<Self> {
        let inviter = user.invited_by_id.map(|id| users::find(conn, id)).transpose()?.flatten();
        let records = PoolRecords::load(conn, pool)?;
        Ok(Self::new(user, &records, inviter.map(|inviter| inviter.username)))
    }
}

async fn list(
    State(app): State<AppState>,
    Inviter { pool, .. }: Inviter,
) -> ApiResult<Json<Vec<UserView>>> {
    let conn = app.db.lock();
    let users = users::all(&conn)?;
    let records = PoolRecords::load(&conn, pool.as_ref())?;
    let names: HashMap<i64, String> =
        users.iter().map(|user| (user.id, user.username.clone())).collect();
    let views = users
        .into_iter()
        .map(|user| {
            let inviter = user.invited_by_id.and_then(|id| names.get(&id).cloned());
            UserView::new(user, &records, inviter)
        })
        .collect();
    Ok(Json(views))
}

/// An invited user and the link that lets them set a password.
#[derive(Serialize)]
pub struct Invitation {
    user: UserView,
    /// The pool they join by setting the password, if any.
    pool: Option<Pool>,
    token: String,
    url: String,
}

/// Issues a link for the user, which also leads to the pool on the page if they have been
/// invited to it.
fn invitation(
    app: &AppState,
    pool: Option<&Pool>,
    user: User,
    headers: &HeaderMap,
) -> ApiResult<Invitation> {
    let token = app.tokens.issue_invitation(&user, pool.map(|pool| pool.id), Utc::now())?;
    let conn = app.db.lock();
    Ok(Invitation {
        url: format!("{}/invitations/{token}", base_url(&app.config, headers)),
        pool: accounts::invitee(&conn, &app.tokens, &token, Utc::now())?.pool,
        user: UserView::load(&conn, pool, user)?,
        token,
    })
}

#[derive(Deserialize)]
pub struct NewUser {
    #[serde(default)]
    username: String,
    /// Whether to invite them to the pool too, and not just to the platform.
    #[serde(default = "yes")]
    to_pool: bool,
}

fn yes() -> bool {
    true
}

async fn create(
    State(app): State<AppState>,
    Inviter { user: inviter, pool }: Inviter,
    headers: HeaderMap,
    Json(new): Json<NewUser>,
) -> ApiResult<(StatusCode, Json<Invitation>)> {
    let username = Username::new(&new.username)
        .map_err(|error| ApiError::invalid(USERNAME, username_problem(&error)))?;
    let user = {
        let mut conn = app.db.lock();
        let mut to_pool = pool.as_ref().filter(|_| new.to_pool);
        if let Some(pool) = to_pool
            && !membership::is_open(&conn, pool, Utc::now())?
        {
            to_pool = None;
        }
        accounts::invite(&mut conn, &username, to_pool, &inviter)?
    };
    Ok((StatusCode::CREATED, Json(invitation(&app, pool.as_ref(), user, &headers)?)))
}

fn username_problem(error: &InvalidUsername) -> &'static str {
    match error {
        InvalidUsername::Blank => "nie może być puste",
        InvalidUsername::TooLong => "jest za długie (maksymalnie 255 znaków)",
    }
}

/// For administrators this also serves as a password reset for users who are already active.
async fn resend_invitation(
    State(app): State<AppState>,
    Inviter { user: inviter, pool }: Inviter,
    Id(id): Id,
    headers: HeaderMap,
) -> ApiResult<Json<Invitation>> {
    let user = users::find(&app.db.lock(), id)?.ok_or(ApiError::NotFound)?;
    if !inviter.may_send_invitation_for(&user) {
        return Err(ApiError::Forbidden);
    }
    Ok(Json(invitation(&app, pool.as_ref(), user, &headers)?))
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
    CurrentUser(viewer): CurrentUser,
    InPool(pool): InPool,
    Id(id): Id,
) -> ApiResult<Json<Profile>> {
    let conn = app.db.lock();
    let user = users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    // Those who invite people know all of them, the others only the participants.
    let username = match participations::find(&conn, pool.id, id)? {
        Some(participation) => participation.username,
        None if viewer.id == id || membership::may_invite(&conn, &pool, &viewer)? => user.username,
        None => return Err(ApiError::NotFound),
    };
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
    Inviter { pool, .. }: Inviter,
    Id(id): Id,
    Json(request): Json<FinRequest>,
) -> ApiResult<Json<UserView>> {
    let pool = pool.ok_or(ApiError::NotFound)?;
    let mut conn = app.db.lock();
    let user = pools::set_fin(&mut conn, &pool, id, request.fin)?;
    Ok(Json(UserView::load(&conn, Some(&pool), user)?))
}

/// Invites someone who already has an account to the pool.
async fn invite(
    State(app): State<AppState>,
    Inviter { pool, .. }: Inviter,
    Id(id): Id,
) -> ApiResult<Json<UserView>> {
    let pool = pool.ok_or(ApiError::NotFound)?;
    let mut conn = app.db.lock();
    let user = membership::invite(&mut conn, &pool, id, Utc::now())?;
    Ok(Json(UserView::load(&conn, Some(&pool), user)?))
}

async fn withdraw(
    State(app): State<AppState>,
    Inviter { pool, .. }: Inviter,
    Id(id): Id,
) -> ApiResult<Json<UserView>> {
    let pool = pool.ok_or(ApiError::NotFound)?;
    let mut conn = app.db.lock();
    let user = membership::withdraw(&mut conn, &pool, id)?;
    Ok(Json(UserView::load(&conn, Some(&pool), user)?))
}

#[derive(Deserialize)]
pub struct PlayersOf {
    /// The id of the pool whose players to invite.
    from: i64,
}

#[derive(Serialize)]
pub struct Invited {
    invited: usize,
}

/// Invites everyone from another pool that the inviter may know about.
async fn invite_players(
    State(app): State<AppState>,
    Inviter { user, pool }: Inviter,
    Json(request): Json<PlayersOf>,
) -> ApiResult<Json<Invited>> {
    let pool = pool.ok_or(ApiError::NotFound)?;
    let mut conn = app.db.lock();
    let mut visible = store::pools::visible_to(&conn, &user)?.into_iter();
    let other = visible.find(|other| other.id == request.from).ok_or(ApiError::NotFound)?;
    let invited = membership::invite_players_of(&mut conn, &pool, &other, Utc::now())?;
    Ok(Json(Invited { invited }))
}

#[derive(Serialize)]
pub struct InvitationLink {
    user: Player,
    url: String,
}

/// Links for everyone who was invited to the pool but cannot sign in to answer, as they
/// have no password yet.
async fn invitation_links(
    State(app): State<AppState>,
    Inviter { user: inviter, pool }: Inviter,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<InvitationLink>>> {
    let pool = pool.ok_or(ApiError::NotFound)?;
    let users = accounts::invited_without_password(&app.db.lock(), &pool)?;
    let base_url = base_url(&app.config, &headers);
    let now = Utc::now();
    let links = users
        .into_iter()
        .filter(|user| inviter.may_send_invitation_for(user))
        .map(|user| {
            let token = app.tokens.issue_invitation(&user, Some(pool.id), now)?;
            Ok(InvitationLink {
                url: format!("{base_url}/invitations/{token}"),
                user: Player { id: user.id, username: user.username },
            })
        })
        .collect::<ApiResult<_>>()?;
    Ok(Json(links))
}

/// Roles left out of the request stay as they are.
#[derive(Deserialize)]
pub struct RolesRequest {
    inviter: Option<bool>,
    scorekeeper: Option<bool>,
}

async fn change_roles(
    State(app): State<AppState>,
    _: Admin,
    InPool(pool): InPool,
    Id(id): Id,
    Json(request): Json<RolesRequest>,
) -> ApiResult<Json<UserView>> {
    let changes = RoleChanges { inviter: request.inviter, scorekeeper: request.scorekeeper };
    let mut conn = app.db.lock();
    let user = pools::change_roles(&mut conn, &pool, id, &changes)?;
    Ok(Json(UserView::load(&conn, Some(&pool), user)?))
}
