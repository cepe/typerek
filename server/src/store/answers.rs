use std::collections::HashSet;

use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Result, Row, ToSql, params};

use super::Timestamp;
use crate::domain::{Answer, Bet};

impl ToSql for Bet {
    fn to_sql(&self, target: Assign) -> Result<()> {
        self.as_str().to_sql(target)
    }
}

impl FromSql for Bet {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value.as_str()?.parse().map_err(FromSqlError::other)
    }
}

fn from_row(row: &Row<'_>) -> Result<Answer> {
    Ok(Answer {
        match_id: row.get("match_id")?,
        user_id: row.get("user_id")?,
        bet: row.get("result")?,
        locked: row.get("locked")?,
    })
}

const SELECT: &str = "SELECT answers.*, participations.user_id
                      FROM answers JOIN participations ON participations.id = participation_id";

pub fn of_pool(conn: &Connection, pool_id: i64) -> Result<Vec<Answer>> {
    conn.prepare_cached(&format!("{SELECT} WHERE pool_id = ?"))?
        .query_map([pool_id], from_row)?
        .collect()
}

/// The bets on a match placed in the given pool.
pub fn of_match(conn: &Connection, pool_id: i64, match_id: i64) -> Result<Vec<Answer>> {
    conn.prepare_cached(&format!("{SELECT} WHERE pool_id = ? AND match_id = ?"))?
        .query_map([pool_id, match_id], from_row)?
        .collect()
}

pub fn of_user(conn: &Connection, pool_id: i64, user_id: i64) -> Result<Vec<Answer>> {
    conn.prepare_cached(&format!("{SELECT} WHERE pool_id = ? AND user_id = ?"))?
        .query_map([pool_id, user_id], from_row)?
        .collect()
}

pub fn find(
    conn: &Connection,
    pool_id: i64,
    match_id: i64,
    user_id: i64,
) -> Result<Option<Answer>> {
    conn.prepare_cached(&format!("{SELECT} WHERE pool_id = ? AND match_id = ? AND user_id = ?"))?
        .query_row([pool_id, match_id, user_id], from_row)
        .optional()
}

/// The users who have placed a bet in the pool.
pub fn bettors(conn: &Connection, pool_id: i64) -> Result<HashSet<i64>> {
    conn.prepare_cached(
        "SELECT user_id FROM participations
         WHERE pool_id = ? AND id IN (SELECT participation_id FROM answers)",
    )?
    .query_map([pool_id], |row| row.get(0))?
    .collect()
}

/// Whether anyone has placed a bet in the pool.
pub fn any_in_pool(conn: &Connection, pool_id: i64) -> Result<bool> {
    conn.prepare_cached(&format!("{SELECT} WHERE pool_id = ?"))?.exists([pool_id])
}

/// Whether the user has placed a bet in any pool.
pub fn any_of_user(conn: &Connection, user_id: i64) -> Result<bool> {
    conn.prepare_cached(&format!("{SELECT} WHERE user_id = ?"))?.exists([user_id])
}

/// Whether anyone has placed a bet on the match, in any pool.
pub fn any_on_match(conn: &Connection, match_id: i64) -> Result<bool> {
    conn.prepare_cached("SELECT 1 FROM answers WHERE match_id = ?")?.exists([match_id])
}

/// Inserts a participant's answer, or replaces the existing one for that match.
pub fn save(conn: &Connection, pool_id: i64, answer: &Answer) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO answers (match_id, participation_id, result, locked, created_at, updated_at)
         SELECT ?2, id, ?4, ?5, ?6, ?6 FROM participations WHERE pool_id = ?1 AND user_id = ?3
         ON CONFLICT (match_id, participation_id) DO UPDATE
         SET result = excluded.result, locked = excluded.locked, updated_at = excluded.updated_at",
    )?
    .execute(params![
        pool_id,
        answer.match_id,
        answer.user_id,
        answer.bet,
        answer.locked,
        Timestamp::now()
    ])?;
    Ok(())
}
