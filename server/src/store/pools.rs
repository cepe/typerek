use rusqlite::{Connection, OptionalExtension, Result, Row, params};

use crate::domain::Pool;

const SELECT: &str = "SELECT pools.*, tournaments.name AS tournament
                      FROM pools JOIN tournaments ON tournaments.id = pools.tournament_id";

fn from_row(row: &Row<'_>) -> Result<Pool> {
    Ok(Pool {
        id: row.get("id")?,
        tournament_id: row.get("tournament_id")?,
        tournament: row.get("tournament")?,
        name: row.get("name")?,
        rewarded_positions: row.get("rewarded_positions")?,
    })
}

/// Every pool, newest first.
pub fn all(conn: &Connection) -> Result<Vec<Pool>> {
    conn.prepare_cached(&format!("{SELECT} ORDER BY pools.id DESC"))?
        .query_map([], from_row)?
        .collect()
}

pub fn of_tournament(conn: &Connection, tournament_id: i64) -> Result<Vec<Pool>> {
    conn.prepare_cached(&format!("{SELECT} WHERE pools.tournament_id = ? ORDER BY pools.id"))?
        .query_map([tournament_id], from_row)?
        .collect()
}

pub fn find(conn: &Connection, id: i64) -> Result<Option<Pool>> {
    conn.prepare_cached(&format!("{SELECT} WHERE pools.id = ?"))?
        .query_row([id], from_row)
        .optional()
}

pub fn newest(conn: &Connection) -> Result<Option<Pool>> {
    conn.prepare_cached(&format!("{SELECT} ORDER BY pools.id DESC LIMIT 1"))?
        .query_row([], from_row)
        .optional()
}

/// Whether the tournament already has a pool of that name.
pub fn exists(conn: &Connection, tournament: &str, name: Option<&str>) -> Result<bool> {
    conn.prepare_cached(&format!("{SELECT} WHERE tournaments.name = ? AND pools.name IS ?"))?
        .exists(params![tournament, name])
}

/// Adds a pool, together with its tournament unless that exists already.
pub fn create(
    conn: &Connection,
    tournament: &str,
    name: Option<&str>,
    rewarded_positions: u32,
) -> Result<Pool> {
    conn.prepare_cached("INSERT INTO tournaments (name) VALUES (?) ON CONFLICT DO NOTHING")?
        .execute([tournament])?;
    let (id, tournament_id) = conn
        .prepare_cached(
            "INSERT INTO pools (tournament_id, name, rewarded_positions)
             SELECT id, ?2, ?3 FROM tournaments WHERE name = ?1 RETURNING id, tournament_id",
        )?
        .query_row(params![tournament, name, rewarded_positions], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    Ok(Pool {
        id,
        tournament_id,
        tournament: tournament.to_owned(),
        name: name.map(str::to_owned),
        rewarded_positions,
    })
}

/// Saves the pool's name and rewarded positions, and the name of its tournament.
pub fn update(conn: &Connection, pool: &Pool) -> Result<()> {
    conn.prepare_cached("UPDATE tournaments SET name = ?2 WHERE id = ?1")?
        .execute(params![pool.tournament_id, pool.tournament])?;
    conn.prepare_cached("UPDATE pools SET name = ?2, rewarded_positions = ?3 WHERE id = ?1")?
        .execute(params![pool.id, pool.name, pool.rewarded_positions])?;
    Ok(())
}
