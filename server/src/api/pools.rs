//! Pools, and the career of a player across them.

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, Json};
use super::validation::{Field, ValidationErrors};
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::{Player, Points, Pool, Standing, User, open_to_newcomers};
use crate::services::{self, membership, pools::PoolDetails};
use crate::store::{matches, participations, pool_invitations, pools, roles, users};

pub const TOURNAMENT: Field = Field { key: "tournament", label: "Turniej" };
const NAME: Field = Field { key: "name", label: "Nazwa ligi" };
const PODIUM: usize = 3;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/pools", get(list).post(create))
        .route("/pools/{id}", put(update))
        .route("/pools/{id}/join", post(join))
        .route("/pools/{id}/decline", post(decline))
        .route("/users/{id}/career", get(career))
}

#[derive(Serialize)]
pub struct PoolSummary {
    #[serde(flatten)]
    pool: Pool,
    players: usize,
    matches: usize,
    finished_matches: usize,
    /// Whether the viewer takes part.
    joined: bool,
    /// Whether the viewer has an invitation to answer.
    invited: bool,
    /// Whether new players can still join.
    open: bool,
    /// Whether the viewer may invite people and confirm that they have settled up.
    can_invite: bool,
    /// Whether the viewer may manage the matches and their results.
    can_manage_matches: bool,
    /// Everyone in the top three; empty until a match has finished.
    podium: Vec<Standing>,
}

impl PoolSummary {
    fn load(app: &App, conn: &Connection, pool: Pool, viewer: &User) -> rusqlite::Result<Self> {
        let matches = matches::of_tournament(conn, pool.tournament_id)?;
        let open = open_to_newcomers(&matches, Utc::now());
        let finished_matches = matches.iter().filter(|game| game.finished()).count();
        let standings = app.rankings.standings(conn, &pool)?;
        let players = standings.len();
        let joined = standings.iter().any(|standing| standing.user.id == viewer.id);
        let podium = standings
            .iter()
            .filter(|standing| finished_matches > 0 && standing.position <= PODIUM)
            .cloned()
            .collect();
        let invited = open && pool_invitations::exists(conn, pool.id, viewer.id)?;
        let can_invite = membership::may_invite(conn, &pool, viewer)?;
        let can_manage_matches =
            viewer.admin || roles::scorekeepers(conn, pool.tournament_id)?.contains(&viewer.id);
        Ok(Self {
            pool,
            players,
            matches: matches.len(),
            finished_matches,
            joined,
            invited,
            open,
            can_invite,
            can_manage_matches,
            podium,
        })
    }
}

/// The pools the viewer may know about, newest first.
async fn list(
    State(app): State<AppState>,
    CurrentUser(viewer): CurrentUser,
) -> ApiResult<Json<Vec<PoolSummary>>> {
    let conn = app.db.lock();
    let summaries = pools::visible_to(&conn, &viewer)?
        .into_iter()
        .map(|pool| PoolSummary::load(&app, &conn, pool, &viewer))
        .collect::<rusqlite::Result<_>>()?;
    Ok(Json(summaries))
}

#[derive(Deserialize)]
pub struct PoolForm {
    #[serde(default)]
    tournament: String,
    /// Only needed when a tournament has several pools.
    name: Option<String>,
    #[serde(default)]
    rewarded_positions: u32,
}

impl PoolForm {
    fn into_details(self) -> ApiResult<PoolDetails> {
        let details = PoolDetails {
            tournament: self.tournament.trim().to_owned(),
            name: self.name.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()),
            rewarded_positions: self.rewarded_positions,
        };
        let mut errors = ValidationErrors::default();
        errors.require_text(TOURNAMENT, &details.tournament);
        if let Some(name) = &details.name {
            errors.require_text(NAME, name);
        }
        errors.into_result().map(|()| details)
    }
}

async fn create(
    State(app): State<AppState>,
    Admin(viewer): Admin,
    Json(form): Json<PoolForm>,
) -> ApiResult<(StatusCode, Json<PoolSummary>)> {
    let details = form.into_details()?;
    let mut conn = app.db.lock();
    let pool = services::pools::create(&mut conn, &details)?;
    Ok((StatusCode::CREATED, Json(PoolSummary::load(&app, &conn, pool, &viewer)?)))
}

async fn update(
    State(app): State<AppState>,
    Admin(viewer): Admin,
    Id(id): Id,
    Json(form): Json<PoolForm>,
) -> ApiResult<Json<PoolSummary>> {
    let details = form.into_details()?;
    let mut conn = app.db.lock();
    let pool = services::pools::update(&mut conn, id, details)?;
    Ok(Json(PoolSummary::load(&app, &conn, pool, &viewer)?))
}

fn visible_pool(conn: &Connection, viewer: &User, id: i64) -> ApiResult<Pool> {
    let mut visible = pools::visible_to(conn, viewer)?.into_iter();
    visible.find(|pool| pool.id == id).ok_or(ApiError::NotFound)
}

/// Accepts an invitation.
async fn join(
    State(app): State<AppState>,
    CurrentUser(viewer): CurrentUser,
    Id(id): Id,
) -> ApiResult<Json<PoolSummary>> {
    let mut conn = app.db.lock();
    let pool = visible_pool(&conn, &viewer, id)?;
    membership::join(&mut conn, &pool, &viewer, Utc::now())?;
    Ok(Json(PoolSummary::load(&app, &conn, pool, &viewer)?))
}

async fn decline(
    State(app): State<AppState>,
    CurrentUser(viewer): CurrentUser,
    Id(id): Id,
) -> ApiResult<StatusCode> {
    let conn = app.db.lock();
    let pool = visible_pool(&conn, &viewer, id)?;
    membership::decline(&conn, &pool, &viewer)?;
    Ok(StatusCode::NO_CONTENT)
}

/// A player's result in one pool.
#[derive(Serialize)]
pub struct Season {
    pool: Pool,
    /// The name they played under at the time.
    username: String,
    position: usize,
    players: usize,
    points: Points,
    accuracy: usize,
}

#[derive(Serialize)]
pub struct Career {
    user: Player,
    /// Newest first. Pools without a finished match are left out, and so are those the
    /// viewer may not know about.
    seasons: Vec<Season>,
}

async fn career(
    State(app): State<AppState>,
    CurrentUser(viewer): CurrentUser,
    Id(id): Id,
) -> ApiResult<Json<Career>> {
    let conn = app.db.lock();
    let user = users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    let mut seasons = Vec::new();
    // Strangers are not to be found, not even by their names.
    let mut acquainted = viewer.admin || viewer.id == id;
    for pool in pools::visible_to(&conn, &viewer)? {
        acquainted = acquainted
            || participations::find(&conn, pool.id, id)?.is_some()
            || membership::may_invite(&conn, &pool, &viewer)?;
        if matches::finished(&conn, pool.tournament_id)?.is_empty() {
            continue;
        }
        let standings = app.rankings.standings(&conn, &pool)?;
        let players = standings.len();
        if let Some(standing) = standings.iter().find(|s| s.user.id == id) {
            seasons.push(Season {
                pool,
                username: standing.user.username.clone(),
                position: standing.position,
                players,
                points: standing.points,
                accuracy: standing.accuracy,
            });
        }
    }
    if !acquainted {
        return Err(ApiError::NotFound);
    }
    Ok(Json(Career { user: Player { id, username: user.username }, seasons }))
}
