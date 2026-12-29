use std::cmp::Reverse;

use axum::Json as Body;
use axum::extract::{Path, State};
use chrono::{DateTime, Utc};
use serde::Serialize;

use super::extract::CurrentUser;
use super::views::ProfileMatch;
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{self, Match, Points, Progress, Standing, Strategy};
use crate::store::{answers, matches, users};

#[derive(Serialize)]
pub struct Ranking {
    entries: Vec<Standing>,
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
    fn new(strategy: Strategy, finished: &[Match]) -> Self {
        let tally = strategy.tally(finished);
        Self {
            key: strategy.key(),
            username: strategy.username(),
            points: tally.points,
            accuracy: tally.accuracy,
        }
    }
}

pub async fn show(State(app): State<AppState>, _: CurrentUser) -> ApiResult<Body<Ranking>> {
    let conn = app.db.lock();
    let finished = matches::finished(&conn)?;
    let mut virtual_players =
        Vec::from(Strategy::ALL.map(|strategy| VirtualPlayer::new(strategy, &finished)));
    virtual_players.sort_by_key(|player| (Reverse(player.points), player.username));
    Ok(Body(Ranking {
        entries: domain::standings(&users::players(&conn)?, &finished, &answers::all(&conn)?),
        perfect_score: finished.iter().map(Match::max_payout).sum(),
        virtual_players,
    }))
}

/// Data for the bump chart: the finished matches and, aligned with them, each player's
/// positions and points.
#[derive(Serialize)]
pub struct History {
    matches: Vec<FinishedMatch>,
    series: Vec<Progress>,
}

#[derive(Serialize)]
struct FinishedMatch {
    id: i64,
    team_a: String,
    team_b: String,
    result_a: Option<i64>,
    result_b: Option<i64>,
    start: DateTime<Utc>,
}

impl From<Match> for FinishedMatch {
    fn from(game: Match) -> Self {
        Self {
            id: game.id,
            team_a: game.team_a,
            team_b: game.team_b,
            result_a: game.result_a,
            result_b: game.result_b,
            start: game.start,
        }
    }
}

pub async fn history(State(app): State<AppState>, _: CurrentUser) -> ApiResult<Body<History>> {
    let conn = app.db.lock();
    let finished = matches::finished(&conn)?;
    let series = domain::history(&users::players(&conn)?, &finished, &answers::all(&conn)?);
    Ok(Body(History { matches: finished.into_iter().map(Into::into).collect(), series }))
}

#[derive(Serialize)]
pub struct VirtualPlayerProfile {
    player: VirtualPlayer,
    started_matches: Vec<ProfileMatch>,
}

/// A benchmark strategy's totals and what it would have bet on each started match.
pub async fn virtual_player(
    State(app): State<AppState>,
    _: CurrentUser,
    Path(key): Path<String>,
) -> ApiResult<Body<VirtualPlayerProfile>> {
    let strategy: Strategy = key.parse().map_err(|_| ApiError::NotFound)?;
    let matches = matches::all(&app.db.lock())?;
    Ok(Body(VirtualPlayerProfile {
        player: VirtualPlayer::new(strategy, &matches),
        started_matches: ProfileMatch::list(matches, Utc::now(), |game| strategy.pick(game)),
    }))
}
