use std::cmp::Reverse;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::routing::get;
use chrono::{DateTime, Utc};
use serde::Serialize;

use super::extract::{CurrentUser, InPool, Json};
use super::matches::ProfileMatch;
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Match, Points, Progress, Standing, Strategy};
use crate::store::matches;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/ranking", get(show))
        .route("/ranking/history", get(history))
        .route("/ranking/virtual_players/{key}", get(virtual_player))
}

#[derive(Serialize)]
pub struct Ranking {
    entries: Arc<Vec<Standing>>,
    /// How many top places are "in the money".
    rewarded_positions: u32,
    /// What a flawless tipster would have scored on the finished matches.
    perfect_score: Points,
    virtual_players: Vec<VirtualPlayer>,
}

#[derive(Serialize)]
struct VirtualPlayer {
    key: &'static str,
    username: &'static str,
    points: Points,
    accuracy: usize,
}

impl VirtualPlayer {
    fn new(strategy: Strategy, matches: &[Match]) -> Self {
        let tally = strategy.tally(matches);
        Self {
            key: strategy.key(),
            username: strategy.username(),
            points: tally.points,
            accuracy: tally.accuracy,
        }
    }
}

async fn show(
    State(app): State<AppState>,
    _: CurrentUser,
    InPool(pool): InPool,
) -> ApiResult<Json<Ranking>> {
    let conn = app.db.lock();
    let finished = matches::finished(&conn, pool.tournament_id)?;
    let mut virtual_players =
        Vec::from(Strategy::ALL.map(|strategy| VirtualPlayer::new(strategy, &finished)));
    virtual_players.sort_by_key(|player| (Reverse(player.points), player.username));
    Ok(Json(Ranking {
        entries: app.rankings.standings(&conn, &pool)?,
        rewarded_positions: pool.rewarded_positions,
        perfect_score: finished.iter().map(Match::max_payout).sum(),
        virtual_players,
    }))
}

/// Data for the bump chart: the finished matches and, aligned with them, each player's
/// positions and points.
#[derive(Serialize)]
pub struct History {
    matches: Vec<FinishedMatch>,
    series: Arc<Vec<Progress>>,
}

#[derive(Serialize)]
struct FinishedMatch {
    id: i64,
    team_a: String,
    team_b: String,
    result_a: Option<u32>,
    result_b: Option<u32>,
    start: DateTime<Utc>,
}

impl From<Match> for FinishedMatch {
    fn from(game: Match) -> Self {
        Self {
            id: game.id,
            team_a: game.team_a,
            team_b: game.team_b,
            result_a: game.score.map(|score| score.a),
            result_b: game.score.map(|score| score.b),
            start: game.start,
        }
    }
}

async fn history(
    State(app): State<AppState>,
    _: CurrentUser,
    InPool(pool): InPool,
) -> ApiResult<Json<History>> {
    let conn = app.db.lock();
    let finished = matches::finished(&conn, pool.tournament_id)?;
    let series = app.rankings.history(&conn, &pool)?;
    Ok(Json(History { matches: finished.into_iter().map(Into::into).collect(), series }))
}

#[derive(Serialize)]
pub struct VirtualPlayerProfile {
    player: VirtualPlayer,
    started_matches: Vec<ProfileMatch>,
}

/// A benchmark strategy's totals and what it would have bet on each started match.
async fn virtual_player(
    State(app): State<AppState>,
    _: CurrentUser,
    InPool(pool): InPool,
    Path(key): Path<String>,
) -> ApiResult<Json<VirtualPlayerProfile>> {
    let strategy: Strategy = key.parse().map_err(|_| ApiError::NotFound)?;
    let matches = matches::of_tournament(&app.db.lock(), pool.tournament_id)?;
    Ok(Json(VirtualPlayerProfile {
        player: VirtualPlayer::new(strategy, &matches),
        started_matches: ProfileMatch::list(matches, Utc::now(), |game| strategy.pick(game)),
    }))
}
