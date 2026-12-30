//! Pools, and the career of a player across them.

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, put};
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, Json};
use super::validation::{Field, ValidationErrors};
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::{Player, Points, Pool, Standing, User, open_to_newcomers};
use crate::services::{self, pools::PoolDetails};
use crate::store::{matches, pools, roles, users};

pub const TOURNAMENT: Field = Field { key: "tournament", label: "Turniej" };
const NAME: Field = Field { key: "name", label: "Nazwa ligi" };
const PODIUM: usize = 3;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/pools", get(list).post(create))
        .route("/pools/{id}", put(update))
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
        let can_invite = viewer.admin || roles::inviters(conn, pool.id)?.contains(&viewer.id);
        let can_manage_matches =
            viewer.admin || roles::scorekeepers(conn, pool.tournament_id)?.contains(&viewer.id);
        Ok(Self {
            pool,
            players,
            matches: matches.len(),
            finished_matches,
            joined,
            open,
            can_invite,
            can_manage_matches,
            podium,
        })
    }
}

/// Every pool, newest first.
async fn list(
    State(app): State<AppState>,
    CurrentUser(viewer): CurrentUser,
) -> ApiResult<Json<Vec<PoolSummary>>> {
    let conn = app.db.lock();
    let summaries = pools::all(&conn)?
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
    /// Newest first; pools without a finished match are left out.
    seasons: Vec<Season>,
}

async fn career(
    State(app): State<AppState>,
    _: CurrentUser,
    Id(id): Id,
) -> ApiResult<Json<Career>> {
    let conn = app.db.lock();
    let user = users::find(&conn, id)?.ok_or(ApiError::NotFound)?;
    let mut seasons = Vec::new();
    for pool in pools::all(&conn)? {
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
    Ok(Json(Career { user: Player { id, username: user.username }, seasons }))
}
