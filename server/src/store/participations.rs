use rusqlite::{Connection, OptionalExtension, Result, Row, params};

use crate::domain::{Participation, Player, collation_key};

fn from_row(row: &Row<'_>) -> Result<Participation> {
    Ok(Participation {
        id: row.get("id")?,
        user_id: row.get("user_id")?,
        username: row.get("username")?,
        fin: row.get("fin")?,
    })
}

/// The pool's participants in alphabetical order.
pub fn of_pool(conn: &Connection, pool_id: i64) -> Result<Vec<Participation>> {
    let mut participations: Vec<Participation> = conn
        .prepare_cached("SELECT * FROM participations WHERE pool_id = ?")?
        .query_map([pool_id], from_row)?
        .collect::<Result<_>>()?;
    participations.sort_by_cached_key(|participation| collation_key(&participation.username));
    Ok(participations)
}

/// The pool's participants as they appear in the ranking.
pub fn players(conn: &Connection, pool_id: i64) -> Result<Vec<Player>> {
    let player = |p: Participation| Player { id: p.user_id, username: p.username };
    Ok(of_pool(conn, pool_id)?.into_iter().map(player).collect())
}

pub fn find(conn: &Connection, pool_id: i64, user_id: i64) -> Result<Option<Participation>> {
    conn.prepare_cached("SELECT * FROM participations WHERE pool_id = ? AND user_id = ?")?
        .query_row([pool_id, user_id], from_row)
        .optional()
}

/// Adds the user to the pool unless they already take part.
pub fn join(conn: &Connection, pool_id: i64, user_id: i64) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO participations (pool_id, user_id, username)
         SELECT ?1, id, username FROM users WHERE id = ?2 ON CONFLICT DO NOTHING",
    )?
    .execute([pool_id, user_id])?;
    Ok(())
}

/// Adds everyone from another pool who does not take part yet. Returns how many there were.
pub fn join_players_of(conn: &Connection, pool_id: i64, other_id: i64) -> Result<usize> {
    conn.prepare_cached(
        "INSERT INTO participations (pool_id, user_id, username)
         SELECT ?1, users.id, users.username
         FROM participations JOIN users ON users.id = user_id WHERE pool_id = ?2
         ON CONFLICT DO NOTHING",
    )?
    .execute([pool_id, other_id])
}

/// Removes the user from the pool, along with any bets.
pub fn delete(conn: &Connection, pool_id: i64, user_id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM participations WHERE pool_id = ? AND user_id = ?")?
        .execute([pool_id, user_id])?;
    Ok(())
}

pub fn set_fin(conn: &Connection, pool_id: i64, user_id: i64, fin: bool) -> Result<()> {
    conn.prepare_cached("UPDATE participations SET fin = ?3 WHERE pool_id = ?1 AND user_id = ?2")?
        .execute(params![pool_id, user_id, fin])?;
    Ok(())
}
