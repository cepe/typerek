//! Managing the matches of a tournament.

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::{Error, Result, notifications};
use crate::domain::{Match, Pool, Score};
use crate::store::{answers, live_scores, matches, reminders};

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

/// Stands for a team that is not known yet.
const UNKNOWN_TEAM: &str = "?";

/// How a match to import relates to those that the tournament already has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Imported {
    New,
    /// It is there already, maybe with teams that were unknown at first. It stays as it is.
    Existing,
    /// New, but there is a match at that time whose teams are not known yet. Maybe it is that.
    SlotTaken,
    /// New, but the teams have another match, which may have been moved.
    OtherTime,
}

/// Adds the matches that the tournament does not have yet; all of them, or none if anything
/// fails. A dry run only tells what would happen.
pub fn import_matches(
    conn: &mut Connection,
    pool: &Pool,
    games: &[Match],
    dry_run: bool,
) -> Result<Vec<Imported>> {
    let tx = conn.transaction()?;
    let results = compare(games, &matches::of_tournament(&tx, pool.tournament_id)?);
    if !dry_run {
        for (game, result) in games.iter().zip(&results) {
            if *result != Imported::Existing {
                matches::create(&tx, pool.tournament_id, game)?;
            }
        }
    }
    tx.commit()?;
    Ok(results)
}

fn compare(games: &[Match], existing: &[Match]) -> Vec<Imported> {
    let same = |a: &Match, b: &Match| {
        (&a.team_a, &a.team_b) == (&b.team_a, &b.team_b)
            || (&a.team_a, &a.team_b) == (&b.team_b, &b.team_a)
    };
    // Whether `b` may be `a` with its unknown teams filled in.
    let fills = |a: &Match, b: &Match| {
        let fits = |a: &str, b: &str| a == b || a == UNKNOWN_TEAM;
        (fits(&a.team_a, &b.team_a) && fits(&a.team_b, &b.team_b))
            || (fits(&a.team_a, &b.team_b) && fits(&a.team_b, &b.team_a))
    };
    let known = |game: &Match| game.team_a != UNKNOWN_TEAM && game.team_b != UNKNOWN_TEAM;
    let half_known = |game: &Match| game.team_a != UNKNOWN_TEAM || game.team_b != UNKNOWN_TEAM;

    let mut results = vec![Imported::New; games.len()];
    // Several matches of unknown teams may start at once, so each counts only once.
    let mut left: Vec<&Match> = existing.iter().collect();
    let mut pair_up = |result, fits: &dyn Fn(&Match, &Match) -> bool| {
        for (game, status) in games.iter().zip(&mut results) {
            if *status == Imported::New
                && let Some(index) = left.iter().position(|other| fits(game, other))
            {
                left.swap_remove(index);
                *status = result;
            }
        }
    };
    pair_up(Imported::Existing, &|new, old| new.start == old.start && same(new, old));
    // Those that would fit any match choose last.
    pair_up(Imported::Existing, &|new, old| {
        new.start == old.start && half_known(new) && fills(new, old)
    });
    pair_up(Imported::Existing, &|new, old| new.start == old.start && fills(new, old));
    pair_up(Imported::SlotTaken, &|new, old| new.start == old.start && fills(old, new));
    pair_up(Imported::OtherTime, &|new, old| known(new) && same(new, old));
    results
}

/// Changes several matches that have not started; all of them, or none if anything fails.
pub fn edit_matches(
    conn: &mut Connection,
    pool: &Pool,
    now: DateTime<Utc>,
    changes: Vec<(i64, MatchChanges)>,
) -> Result<()> {
    let tx = conn.transaction()?;
    for (id, changes) in changes {
        let game = matches::find(&tx, pool.tournament_id, id)?.ok_or(Error::NotFound)?;
        if game.started(now) {
            return Err(Error::MatchStarted);
        }
        edit(&tx, pool, id, now, changes)?;
    }
    tx.commit()?;
    Ok(())
}

/// Sets or, with `None`, removes the score of a match in progress. It is not news and counts
/// for nothing.
pub fn set_live_score(
    conn: &mut Connection,
    pool: &Pool,
    id: i64,
    now: DateTime<Utc>,
    user_id: i64,
    score: Option<Score>,
) -> Result<()> {
    let tx = conn.transaction()?;
    let game = matches::find(&tx, pool.tournament_id, id)?.ok_or(Error::NotFound)?;
    if game.finished() {
        return Err(Error::MatchFinished);
    }
    if !game.started(now) {
        return Err(Error::MatchNotStarted);
    }
    match score {
        Some(score) => live_scores::set(&tx, id, score, user_id)?,
        None => live_scores::delete(&tx, id)?,
    }
    tx.commit()?;
    Ok(())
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
    let game = edit(&tx, pool, id, now, changes)?;
    tx.commit()?;
    Ok(game)
}

/// Expects to run in a transaction.
fn edit(
    conn: &Connection,
    pool: &Pool,
    id: i64,
    now: DateTime<Utc>,
    changes: MatchChanges,
) -> Result<Match> {
    let before = matches::find(conn, pool.tournament_id, id)?.ok_or(Error::NotFound)?;
    let mut game = before.clone();
    changes.apply_to(&mut game);
    // Everyone's bets are public by now, so betting must not open again.
    if !game.started(now) && bets_revealed(conn, &before, now)? {
        return Err(Error::MatchStarted);
    }
    if game.start != before.start {
        reminders::forget(conn, id)?;
    }
    matches::update(conn, &game)?;
    // The final result replaces the live score; a postponed match has none.
    if game.finished() || !game.started(now) {
        live_scores::delete(conn, id)?;
    }
    // Only entering the result is news; later corrections are not.
    if !before.finished() && game.finished() {
        notifications::announce_result(conn, pool.tournament_id, &game)?;
    }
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
