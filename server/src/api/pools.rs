//! Pools, and the career of a player across them.

use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, Json};
use super::validation::{Field, ValidationErrors};
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::{Player, Points, Pool, Standing, User};
use crate::store::{matches, pools, users};

const TOURNAMENT: Field = Field { key: "tournament", label: "Turniej" };
const NAME: Field = Field { key: "name", label: "Nazwa ligi" };
const PODIUM: usize = 3;

#[derive(Serialize)]
pub struct PoolSummary {
    #[serde(flatten)]
    pool: Pool,
    players: usize,
    matches: usize,
    finished_matches: usize,
    /// Whether the viewer takes part.
    joined: bool,
    /// Everyone in the top three; empty until a match has finished.
    podium: Vec<Standing>,
}

impl PoolSummary {
    fn load(app: &App, conn: &Connection, pool: Pool, viewer: &User) -> rusqlite::Result<Self> {
        let matches = matches::of_tournament(conn, pool.tournament_id)?;
        let finished_matches = matches.iter().filter(|game| game.finished()).count();
        let standings = app.standings(conn, &pool)?;
        let players = standings.len();
        let joined = standings.iter().any(|standing| standing.user.id == viewer.id);
        let podium = standings
            .iter()
            .filter(|standing| finished_matches > 0 && standing.position <= PODIUM)
            .cloned()
            .collect();
        Ok(Self { pool, players, matches: matches.len(), finished_matches, joined, podium })
    }
}

/// Every pool, newest first.
pub async fn index(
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
    /// Trims the names and checks them; `taken` tells whether another pool has them.
    fn validate(self, taken: impl FnOnce(&Self) -> rusqlite::Result<bool>) -> ApiResult<Self> {
        let form = Self {
            tournament: self.tournament.trim().to_owned(),
            name: self.name.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()),
            ..self
        };
        let mut errors = ValidationErrors::default();
        errors.require_text(TOURNAMENT, &form.tournament);
        if let Some(name) = &form.name {
            errors.require_text(NAME, name);
        }
        if taken(&form)? {
            errors.add(TOURNAMENT, "już istnieje");
        }
        errors.into_result().map(|()| form)
    }
}

/// Adds a pool, which becomes the one shown by default.
pub async fn create(
    State(app): State<AppState>,
    Admin(viewer): Admin,
    Json(form): Json<PoolForm>,
) -> ApiResult<(StatusCode, Json<PoolSummary>)> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    let form = form.validate(|form| pools::exists(&tx, &form.tournament, form.name.as_deref()))?;
    let pool = pools::create(&tx, &form.tournament, form.name.as_deref(), form.rewarded_positions)?;
    let summary = PoolSummary::load(&app, &tx, pool, &viewer)?;
    tx.commit()?;
    Ok((StatusCode::CREATED, Json(summary)))
}

pub async fn update(
    State(app): State<AppState>,
    Admin(viewer): Admin,
    Id(id): Id,
    Json(form): Json<PoolForm>,
) -> ApiResult<Json<PoolSummary>> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    let pool = pools::find(&tx, id)?.ok_or(ApiError::NotFound)?;
    let others = pools::all(&tx)?.into_iter().filter(|other| other.id != id).collect::<Vec<_>>();
    let form = form.validate(|form| {
        Ok(others.iter().any(|other| {
            if other.tournament_id == pool.tournament_id {
                other.name == form.name
            } else {
                other.tournament == form.tournament
            }
        }))
    })?;
    let pool = Pool {
        tournament: form.tournament,
        name: form.name,
        rewarded_positions: form.rewarded_positions,
        ..pool
    };
    pools::update(&tx, &pool)?;
    let summary = PoolSummary::load(&app, &tx, pool, &viewer)?;
    tx.commit()?;
    Ok(Json(summary))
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

pub async fn career(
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
        let standings = app.standings(&conn, &pool)?;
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
