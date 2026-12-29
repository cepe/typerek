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

pub fn all(conn: &Connection) -> Result<Vec<Answer>> {
    conn.prepare_cached("SELECT * FROM answers")?.query_map([], from_row)?.collect()
}

pub fn of_match(conn: &Connection, match_id: i64) -> Result<Vec<Answer>> {
    conn.prepare_cached("SELECT * FROM answers WHERE match_id = ?")?
        .query_map([match_id], from_row)?
        .collect()
}

pub fn of_user(conn: &Connection, user_id: i64) -> Result<Vec<Answer>> {
    conn.prepare_cached("SELECT * FROM answers WHERE user_id = ?")?
        .query_map([user_id], from_row)?
        .collect()
}

pub fn find(conn: &Connection, match_id: i64, user_id: i64) -> Result<Option<Answer>> {
    conn.prepare_cached("SELECT * FROM answers WHERE match_id = ? AND user_id = ?")?
        .query_row([match_id, user_id], from_row)
        .optional()
}

/// Inserts the answer, or replaces the user's existing one for that match.
pub fn save(conn: &Connection, answer: &Answer) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO answers (match_id, user_id, result, locked, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)
         ON CONFLICT (match_id, user_id) DO UPDATE
         SET result = excluded.result, locked = excluded.locked, updated_at = excluded.updated_at",
    )?
    .execute(params![
        answer.match_id,
        answer.user_id,
        answer.bet,
        answer.locked,
        Timestamp::now()
    ])?;
    Ok(())
}
