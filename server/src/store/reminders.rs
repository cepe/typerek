//! Which reminders have been sent, so that none is sent twice.

use std::collections::HashSet;

use rusqlite::{Connection, Result, params};

use super::Timestamp;

/// Participations already reminded about the match in the given window.
pub fn sent(conn: &Connection, match_id: i64, window_hours: i64) -> Result<HashSet<i64>> {
    conn.prepare_cached(
        "SELECT participation_id FROM match_reminders WHERE match_id = ? AND window_hours = ?",
    )?
    .query_map([match_id, window_hours], |row| row.get(0))?
    .collect()
}

/// Lets the reminders about a match go out again, for its new start.
pub fn forget(conn: &Connection, match_id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM match_reminders WHERE match_id = ?")?.execute([match_id])?;
    Ok(())
}

pub fn mark(
    conn: &Connection,
    participation_id: i64,
    match_id: i64,
    window_hours: i64,
) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO match_reminders (participation_id, match_id, window_hours, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4) ON CONFLICT DO NOTHING",
    )?
    .execute(params![participation_id, match_id, window_hours, Timestamp::now()])?;
    Ok(())
}
