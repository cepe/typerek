//! Placing and locking bets.

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use thiserror::Error;

use crate::domain::{Answer, Bet, Pool, User};
use crate::store::{answers, matches, participations};

#[derive(Debug, Error)]
pub enum BettingError {
    #[error("Mecz nie został znaleziony.")]
    MatchNotFound,
    #[error("Mecz już się rozpoczął.")]
    MatchAlreadyStarted,
    #[error("Typ jest zablokowany.")]
    AnswerLocked,
    #[error("Najpierw zatypuj mecz.")]
    NoAnswer,
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
}

/// Records the user's bet, replacing an earlier one. The first bet makes the user a
/// participant of the pool. Expects to run in a transaction.
pub fn place_bet(
    conn: &Connection,
    pool: &Pool,
    user: &User,
    match_id: i64,
    bet: Bet,
    now: DateTime<Utc>,
) -> Result<Answer, BettingError> {
    ensure_open(conn, pool, match_id, now)?;
    let locked =
        answers::find(conn, pool.id, match_id, user.id)?.is_some_and(|answer| answer.locked);
    if locked && user.settings.bet_lock {
        return Err(BettingError::AnswerLocked);
    }
    participations::join(conn, pool.id, user.id)?;
    save(conn, pool, Answer { match_id, user_id: user.id, bet, locked })
}

/// Protects the user's bet against accidental changes, or lifts the protection.
pub fn set_lock(
    conn: &Connection,
    pool: &Pool,
    user: &User,
    match_id: i64,
    locked: bool,
    now: DateTime<Utc>,
) -> Result<Answer, BettingError> {
    ensure_open(conn, pool, match_id, now)?;
    let answer = answers::find(conn, pool.id, match_id, user.id)?.ok_or(BettingError::NoAnswer)?;
    save(conn, pool, Answer { locked, ..answer })
}

fn ensure_open(
    conn: &Connection,
    pool: &Pool,
    match_id: i64,
    now: DateTime<Utc>,
) -> Result<(), BettingError> {
    let game =
        matches::find(conn, pool.tournament_id, match_id)?.ok_or(BettingError::MatchNotFound)?;
    if game.started(now) || game.finished() {
        return Err(BettingError::MatchAlreadyStarted);
    }
    Ok(())
}

fn save(conn: &Connection, pool: &Pool, answer: Answer) -> Result<Answer, BettingError> {
    answers::save(conn, pool.id, &answer)?;
    Ok(answer)
}
