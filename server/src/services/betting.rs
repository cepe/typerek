//! Placing and locking bets.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result};
use crate::domain::{Answer, Bet, Pool, User};
use crate::store::{answers, matches, participations};

/// Records the bet of a participant of the pool, replacing an earlier one.
pub fn place_bet(
    conn: &mut Connection,
    pool: &Pool,
    user: &User,
    match_id: i64,
    bet: Bet,
    now: DateTime<Utc>,
) -> Result<Answer> {
    let tx = conn.transaction()?;
    ensure_open(&tx, pool, match_id, now)?;
    let locked =
        answers::find(&tx, pool.id, match_id, user.id)?.is_some_and(|answer| answer.locked);
    if locked && user.settings.bet_lock {
        return Err(Error::BetLocked);
    }
    participations::find(&tx, pool.id, user.id)?.ok_or(Error::NotInPool)?;
    let answer = Answer { match_id, user_id: user.id, bet, locked };
    answers::save(&tx, pool.id, &answer)?;
    tx.commit()?;
    Ok(answer)
}

/// Protects the user's bet against accidental changes, or lifts the protection.
pub fn set_lock(
    conn: &mut Connection,
    pool: &Pool,
    user: &User,
    match_id: i64,
    locked: bool,
    now: DateTime<Utc>,
) -> Result<Answer> {
    let tx = conn.transaction()?;
    ensure_open(&tx, pool, match_id, now)?;
    let answer = answers::find(&tx, pool.id, match_id, user.id)?.ok_or(Error::NoBet)?;
    let answer = Answer { locked, ..answer };
    answers::save(&tx, pool.id, &answer)?;
    tx.commit()?;
    Ok(answer)
}

fn ensure_open(conn: &Connection, pool: &Pool, match_id: i64, now: DateTime<Utc>) -> Result<()> {
    let game = matches::find(conn, pool.tournament_id, match_id)?.ok_or(Error::NotFound)?;
    if game.open_for_bets(now) { Ok(()) } else { Err(Error::MatchStarted) }
}
