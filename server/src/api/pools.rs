//! Pools, and what can be told across them: careers and the hall of fame.

use std::cmp::Reverse;
use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Id, Json};
use super::validation::{Field, ValidationErrors};
use super::views::current_standings;
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Match, Player, Points, Pool, Standing, collation_key};
use crate::store::{matches, pools, users};

const TOURNAMENT: Field = Field { key: "tournament", label: "Turniej" };
const NAME: Field = Field { key: "name", label: "Nazwa ligi" };
const PODIUM: usize = 3;
/// Longer than any break between matches of one tournament.
const LONGEST_BREAK: TimeDelta = TimeDelta::days(10);

#[derive(Serialize)]
pub struct PoolSummary {
    #[serde(flatten)]
    pool: Pool,
    players: usize,
    matches: usize,
    finished_matches: usize,
    /// Everyone in the top three; empty until a match has finished.
    podium: Vec<Standing>,
}

impl PoolSummary {
    fn load(conn: &Connection, pool: Pool) -> rusqlite::Result<Self> {
        let matches = matches::of_tournament(conn, pool.tournament_id)?;
        let finished_matches = matches.iter().filter(|game| game.finished()).count();
        let mut podium = current_standings(conn, &pool)?;
        let players = podium.len();
        podium.retain(|standing| finished_matches > 0 && standing.position <= PODIUM);
        Ok(Self { pool, players, matches: matches.len(), finished_matches, podium })
    }
}

/// Every pool, newest first.
pub async fn index(
    State(app): State<AppState>,
    _: CurrentUser,
) -> ApiResult<Json<Vec<PoolSummary>>> {
    let conn = app.db.lock();
    let summaries = pools::all(&conn)?
        .into_iter()
        .map(|pool| PoolSummary::load(&conn, pool))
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
    _: Admin,
    Json(form): Json<PoolForm>,
) -> ApiResult<(StatusCode, Json<PoolSummary>)> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    let form = form.validate(|form| pools::exists(&tx, &form.tournament, form.name.as_deref()))?;
    let pool = pools::create(&tx, &form.tournament, form.name.as_deref(), form.rewarded_positions)?;
    let summary = PoolSummary::load(&tx, pool)?;
    tx.commit()?;
    Ok((StatusCode::CREATED, Json(summary)))
}

pub async fn update(
    State(app): State<AppState>,
    _: Admin,
    Id(id): Id,
    Json(form): Json<PoolForm>,
) -> ApiResult<Json<PoolSummary>> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    let pool = pools::find(&tx, id)?.ok_or(ApiError::NotFound)?;
    let others = pools::all(&tx)?.into_iter().filter(|other| other.id != id).collect::<Vec<_>>();
    let form = form.validate(|form| {
        Ok(others.iter().any(|other| {
            other.tournament == form.tournament
                && (other.tournament_id != pool.tournament_id || other.name == form.name)
        }))
    })?;
    let pool = Pool {
        tournament: form.tournament,
        name: form.name,
        rewarded_positions: form.rewarded_positions,
        ..pool
    };
    pools::update(&tx, &pool)?;
    let summary = PoolSummary::load(&tx, pool)?;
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
        let standings = current_standings(&conn, &pool)?;
        let players = standings.len();
        if let Some(standing) = standings.into_iter().find(|s| s.user.id == id) {
            seasons.push(Season {
                pool,
                username: standing.user.username,
                position: standing.position,
                players,
                points: standing.points,
                accuracy: standing.accuracy,
            });
        }
    }
    Ok(Json(Career { user: Player { id, username: user.username }, seasons }))
}

/// A player's totals over all completed pools.
#[derive(Serialize)]
pub struct Totals {
    user: Player,
    editions: usize,
    wins: usize,
    podiums: usize,
    points: Points,
    accuracy: usize,
}

impl Totals {
    fn new(user: Player) -> Self {
        Self { user, editions: 0, wins: 0, podiums: 0, points: Points::ZERO, accuracy: 0 }
    }

    fn add(&mut self, standing: &Standing) {
        self.editions += 1;
        self.wins += usize::from(standing.position == 1);
        self.podiums += usize::from(standing.position <= PODIUM);
        self.points += standing.points;
        self.accuracy += standing.accuracy;
    }
}

/// Whether the tournament is over. The schedule may still be missing the next stage, so
/// some time has to pass without a match.
fn completed(matches: &[Match], now: DateTime<Utc>) -> bool {
    let over = |game: &Match| game.finished() && game.start + LONGEST_BREAK < now;
    !matches.is_empty() && matches.iter().all(over)
}

/// The all-time table: most wins first, then podiums, then points.
pub async fn hall_of_fame(
    State(app): State<AppState>,
    _: CurrentUser,
) -> ApiResult<Json<Vec<Totals>>> {
    let now = Utc::now();
    let conn = app.db.lock();
    let mut totals: HashMap<i64, Totals> = users::all(&conn)?
        .into_iter()
        .map(|user| (user.id, Totals::new(Player { id: user.id, username: user.username })))
        .collect();
    for pool in pools::all(&conn)? {
        let matches = matches::of_tournament(&conn, pool.tournament_id)?;
        if !completed(&matches, now) {
            continue;
        }
        for standing in current_standings(&conn, &pool)? {
            if let Some(player) = totals.get_mut(&standing.user.id) {
                player.add(&standing);
            }
        }
    }
    let mut table: Vec<Totals> =
        totals.into_values().filter(|player| player.editions > 0).collect();
    table.sort_by_cached_key(|player| {
        let results = (player.wins, player.podiums, player.points);
        (Reverse(results), collation_key(&player.user.username))
    });
    Ok(Json(table))
}
