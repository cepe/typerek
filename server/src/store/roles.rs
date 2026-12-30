//! What players may do besides playing. Administrators are not listed here.

use std::collections::HashSet;

use rusqlite::{Connection, Result};

/// The users who may invite people to the pool.
pub fn inviters(conn: &Connection, pool_id: i64) -> Result<HashSet<i64>> {
    conn.prepare_cached("SELECT user_id FROM inviters WHERE pool_id = ?")?
        .query_map([pool_id], |row| row.get(0))?
        .collect()
}

/// The users who may manage the tournament's matches.
pub fn scorekeepers(conn: &Connection, tournament_id: i64) -> Result<HashSet<i64>> {
    conn.prepare_cached("SELECT user_id FROM scorekeepers WHERE tournament_id = ?")?
        .query_map([tournament_id], |row| row.get(0))?
        .collect()
}

pub fn set_inviter(conn: &Connection, pool_id: i64, user_id: i64, granted: bool) -> Result<()> {
    let sql = if granted {
        "INSERT INTO inviters (pool_id, user_id) VALUES (?, ?) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM inviters WHERE pool_id = ? AND user_id = ?"
    };
    conn.prepare_cached(sql)?.execute([pool_id, user_id])?;
    Ok(())
}

pub fn set_scorekeeper(
    conn: &Connection,
    tournament_id: i64,
    user_id: i64,
    granted: bool,
) -> Result<()> {
    let sql = if granted {
        "INSERT INTO scorekeepers (tournament_id, user_id) VALUES (?, ?) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM scorekeepers WHERE tournament_id = ? AND user_id = ?"
    };
    conn.prepare_cached(sql)?.execute([tournament_id, user_id])?;
    Ok(())
}
