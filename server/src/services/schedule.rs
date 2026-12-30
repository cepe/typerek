//! Managing the matches of a tournament.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result, notifications};
use crate::domain::{Match, Pool};
use crate::store::{answers, matches, reminders};

/// Changes a match. Entering its result queues the news about it.
pub fn edit_match(
    conn: &mut Connection,
    pool: &Pool,
    id: i64,
    now: DateTime<Utc>,
    change: impl FnOnce(&mut Match),
) -> Result<Match> {
    let tx = conn.transaction()?;
    let before = matches::find(&tx, pool.tournament_id, id)?.ok_or(Error::NotFound)?;
    let mut game = before.clone();
    change(&mut game);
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
