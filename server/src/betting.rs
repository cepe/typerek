//! Placing and locking bets.

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use thiserror::Error;

use crate::domain::{Answer, Bet, User};
use crate::store::{answers, matches};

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

/// Records the user's bet, replacing an earlier one.
pub fn place_bet(
    conn: &Connection,
    user: &User,
    match_id: i64,
    bet: Bet,
    now: DateTime<Utc>,
) -> Result<Answer, BettingError> {
    ensure_open(conn, match_id, now)?;
    let locked = answers::find(conn, match_id, user.id)?.is_some_and(|answer| answer.locked);
    if locked && user.settings.bet_lock {
        return Err(BettingError::AnswerLocked);
    }
    save(conn, Answer { match_id, user_id: user.id, bet, locked })
}

/// Protects the user's bet against accidental changes, or lifts the protection.
pub fn set_lock(
    conn: &Connection,
    user: &User,
    match_id: i64,
    locked: bool,
    now: DateTime<Utc>,
) -> Result<Answer, BettingError> {
    ensure_open(conn, match_id, now)?;
    let answer = answers::find(conn, match_id, user.id)?.ok_or(BettingError::NoAnswer)?;
    save(conn, Answer { locked, ..answer })
}

fn ensure_open(conn: &Connection, match_id: i64, now: DateTime<Utc>) -> Result<(), BettingError> {
    let game = matches::find(conn, match_id)?.ok_or(BettingError::MatchNotFound)?;
    if game.started(now) {
        return Err(BettingError::MatchAlreadyStarted);
    }
    Ok(())
}

fn save(conn: &Connection, answer: Answer) -> Result<Answer, BettingError> {
    answers::save(conn, &answer)?;
    Ok(answer)
}
