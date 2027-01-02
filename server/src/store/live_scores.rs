use std::collections::HashMap;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use serde::Serialize;

use super::Timestamp;
use crate::domain::Score;

/// The score of a match in progress.
#[derive(Clone, Debug, Serialize)]
pub struct LiveScore {
    pub result_a: u32,
    pub result_b: u32,
    pub updated_at: DateTime<Utc>,
    /// Who entered it; missing once that account is gone.
    pub updated_by: Option<String>,
}

impl LiveScore {
    pub fn score(&self) -> Score {
        Score { a: self.result_a, b: self.result_b }
    }
}

const SELECT: &str = "SELECT l.match_id, l.result_a, l.result_b, l.updated_at, u.username
     FROM live_scores l LEFT JOIN users u ON u.id = l.updated_by";

fn from_row(row: &Row<'_>) -> Result<(i64, LiveScore)> {
    let live = LiveScore {
        result_a: row.get("result_a")?,
        result_b: row.get("result_b")?,
        updated_at: row.get::<_, Timestamp>("updated_at")?.0,
        updated_by: row.get("username")?,
    };
    Ok((row.get("match_id")?, live))
}

pub fn find(conn: &Connection, match_id: i64) -> Result<Option<LiveScore>> {
    conn.prepare_cached(&format!("{SELECT} WHERE l.match_id = ?"))?
        .query_row([match_id], from_row)
        .optional()
        .map(|found| found.map(|(_, live)| live))
}

/// The live scores of the tournament's matches, by match id.
pub fn of_tournament(conn: &Connection, tournament_id: i64) -> Result<HashMap<i64, LiveScore>> {
    conn.prepare_cached(&format!(
        "{SELECT} JOIN matches m ON m.id = l.match_id WHERE m.tournament_id = ?"
    ))?
    .query_map([tournament_id], from_row)?
    .collect()
}

pub fn set(conn: &Connection, match_id: i64, score: Score, user_id: i64) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO live_scores (match_id, result_a, result_b, updated_by, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (match_id) DO UPDATE
         SET result_a = ?2, result_b = ?3, updated_by = ?4, updated_at = ?5",
    )?
    .execute(params![match_id, score.a, score.b, user_id, Timestamp::now()])?;
    Ok(())
}

pub fn delete(conn: &Connection, match_id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM live_scores WHERE match_id = ?")?.execute([match_id])?;
    Ok(())
}
