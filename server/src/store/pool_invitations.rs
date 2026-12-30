//! Invitations to pools that wait for an answer.

use std::collections::HashSet;

use rusqlite::{Connection, Result};

/// The users invited to the pool.
pub fn of_pool(conn: &Connection, pool_id: i64) -> Result<HashSet<i64>> {
    conn.prepare_cached("SELECT user_id FROM pool_invitations WHERE pool_id = ?")?
        .query_map([pool_id], |row| row.get(0))?
        .collect()
}

pub fn exists(conn: &Connection, pool_id: i64, user_id: i64) -> Result<bool> {
    conn.prepare_cached("SELECT 1 FROM pool_invitations WHERE pool_id = ? AND user_id = ?")?
        .exists([pool_id, user_id])
}

/// Invites a user unless they already take part or have been invited.
pub fn create(conn: &Connection, pool_id: i64, user_id: i64) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO pool_invitations (pool_id, user_id)
         SELECT ?1, ?2 WHERE NOT EXISTS
             (SELECT 1 FROM participations WHERE pool_id = ?1 AND user_id = ?2)
         ON CONFLICT DO NOTHING",
    )?
    .execute([pool_id, user_id])?;
    Ok(())
}

/// Invites everyone from another pool who does not take part and has not been invited
/// yet. Returns how many there were.
pub fn create_for_players_of(conn: &Connection, pool_id: i64, other_id: i64) -> Result<usize> {
    conn.prepare_cached(
        "INSERT INTO pool_invitations (pool_id, user_id)
         SELECT ?1, user_id FROM participations WHERE pool_id = ?2 AND user_id NOT IN
             (SELECT user_id FROM participations WHERE pool_id = ?1)
         ON CONFLICT DO NOTHING",
    )?
    .execute([pool_id, other_id])
}

/// Returns whether there was an invitation.
pub fn delete(conn: &Connection, pool_id: i64, user_id: i64) -> Result<bool> {
    let deleted = conn
        .prepare_cached("DELETE FROM pool_invitations WHERE pool_id = ? AND user_id = ?")?
        .execute([pool_id, user_id])?;
    Ok(deleted > 0)
}
