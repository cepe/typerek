use std::collections::HashMap;

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::app::App;
use crate::domain::{Answer, Bet, Match, Odds, Player, Points, Pool, Standing, User};

#[derive(Serialize)]
pub struct MatchView {
    id: i64,
    team_a: String,
    team_b: String,
    start: DateTime<Utc>,
    started: bool,
    finished: bool,
    result_a: Option<u32>,
    result_b: Option<u32>,
    odds: Odds,
    /// The viewer's own bet.
    my_answer: Option<Bet>,
    my_locked: bool,
}

impl MatchView {
    pub fn new(game: Match, mine: Option<&Answer>, now: DateTime<Utc>) -> Self {
        Self {
            started: game.started(now),
            finished: game.finished(),
            id: game.id,
            team_a: game.team_a,
            team_b: game.team_b,
            start: game.start,
            result_a: game.score.map(|score| score.a),
            result_b: game.score.map(|score| score.b),
            odds: game.odds,
            my_answer: mine.map(|answer| answer.bet),
            my_locked: mine.is_some_and(|answer| answer.locked),
        }
    }
}

/// A match with everyone's bets, which stay secret until it starts.
#[derive(Serialize)]
pub struct MatchDetail {
    #[serde(flatten)]
    game: MatchView,
    #[serde(skip_serializing_if = "Option::is_none")]
    participants: Option<Vec<Participant>>,
}

#[derive(Serialize)]
struct Participant {
    user: Player,
    result: Option<Bet>,
    position: usize,
    points: Points,
}

impl MatchDetail {
    /// `answers` are all bets on this match, `standings` the current ranking in the
    /// order the participants should be listed.
    pub fn new(
        game: Match,
        viewer: &User,
        answers: &[Answer],
        standings: &[Standing],
        now: DateTime<Utc>,
    ) -> Self {
        let by_user: HashMap<i64, &Answer> = answers.iter().map(|a| (a.user_id, a)).collect();
        let participants = game.started(now).then(|| {
            standings
                .iter()
                .map(|standing| Participant {
                    user: standing.user.clone(),
                    result: by_user.get(&standing.user.id).map(|answer| answer.bet),
                    position: standing.position,
                    points: standing.points,
                })
                .collect()
        });
        Self { game: MatchView::new(game, by_user.get(&viewer.id).copied(), now), participants }
    }
}

/// A started match as listed on a profile, with the bet of the profile's owner.
#[derive(Serialize)]
pub struct ProfileMatch {
    #[serde(flatten)]
    game: MatchView,
    answer: Option<Bet>,
}

impl ProfileMatch {
    /// The started matches, latest first.
    pub fn list(
        matches: Vec<Match>,
        now: DateTime<Utc>,
        bet: impl Fn(&Match) -> Option<Bet>,
    ) -> Vec<Self> {
        matches
            .into_iter()
            .rev()
            .filter(|game| game.started(now))
            .map(|game| Self { answer: bet(&game), game: MatchView::new(game, None, now) })
            .collect()
    }
}

/// The pool's ranking as of now, listed alphabetically.
pub fn alphabetical_standings(
    app: &App,
    conn: &Connection,
    pool: &Pool,
) -> rusqlite::Result<Vec<Standing>> {
    let mut standings = app.rankings.standings(conn, pool)?.to_vec();
    standings.sort_by_cached_key(|s| crate::domain::collation_key(&s.user.username));
    Ok(standings)
}
