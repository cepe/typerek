//! Managing the matches of a tournament.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result, notifications};
use crate::domain::{Match, Pool, Score};
use crate::store::{answers, matches, reminders};

/// A change to a field that may be empty.
#[derive(Clone, Copy, Default)]
pub enum Change<T> {
    #[default]
    Keep,
    Set(Option<T>),
}

impl<T> Change<T> {
    fn apply_to(self, field: &mut Option<T>) {
        if let Self::Set(value) = self {
            *field = value;
        }
    }
}

/// What to change about a match; the rest keeps its value.
pub struct MatchChanges {
    pub team_a: Option<String>,
    pub team_b: Option<String>,
    pub start: Option<DateTime<Utc>>,
    pub win_a: Change<f64>,
    pub tie: Change<f64>,
    pub win_b: Change<f64>,
    pub win_tie_a: Change<f64>,
    pub win_tie_b: Change<f64>,
    pub not_tie: Change<f64>,
    pub score: Change<Score>,
}

impl MatchChanges {
    pub fn apply_to(self, game: &mut Match) {
        if let Some(team) = self.team_a {
            game.team_a = team;
        }
        if let Some(team) = self.team_b {
            game.team_b = team;
        }
        if let Some(start) = self.start {
            game.start = start;
        }
        self.win_a.apply_to(&mut game.odds.win_a);
        self.tie.apply_to(&mut game.odds.tie);
        self.win_b.apply_to(&mut game.odds.win_b);
        self.win_tie_a.apply_to(&mut game.odds.win_tie_a);
        self.win_tie_b.apply_to(&mut game.odds.win_tie_b);
        self.not_tie.apply_to(&mut game.odds.not_tie);
        self.score.apply_to(&mut game.score);
    }
}

/// Adds a match, which gets a new id.
pub fn create_match(conn: &Connection, pool: &Pool, game: Match) -> Result<Match> {
    let id = matches::create(conn, pool.tournament_id, &game)?;
    Ok(Match { id, ..game })
}

/// Changes a match. Entering its result queues the news about it.
pub fn edit_match(
    conn: &mut Connection,
    pool: &Pool,
    id: i64,
    now: DateTime<Utc>,
    changes: MatchChanges,
) -> Result<Match> {
    let tx = conn.transaction()?;
    let before = matches::find(&tx, pool.tournament_id, id)?.ok_or(Error::NotFound)?;
    let mut game = before.clone();
    changes.apply_to(&mut game);
    // Everyone's bets are public by now, so betting must not open again.
    if !game.started(now) && bets_revealed(&tx, &before, now)? {
        return Err(Error::MatchStarted);
    }
    if game.start != before.start {
        reminders::forget(&tx, id)?;
    }
    matches::update(&tx, &game)?;
    // Only entering the result is news; later corrections are not.
    if !before.finished() && game.finished() {
        notifications::announce_result(&tx, pool.tournament_id, &game)?;
    }
    tx.commit()?;
    Ok(game)
}

/// Deletes a match, together with the bets on it as long as it has not started.
pub fn delete_match(conn: &mut Connection, pool: &Pool, id: i64, now: DateTime<Utc>) -> Result<()> {
    let tx = conn.transaction()?;
    let game = matches::find(&tx, pool.tournament_id, id)?.ok_or(Error::NotFound)?;
    if bets_revealed(&tx, &game, now)? {
        return Err(Error::MatchStarted);
    }
    matches::delete(&tx, id)?;
    tx.commit()?;
    Ok(())
}

fn bets_revealed(conn: &Connection, game: &Match, now: DateTime<Utc>) -> Result<bool> {
    Ok(game.started(now) && answers::any_on_match(conn, game.id)?)
}
