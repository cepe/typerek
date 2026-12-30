//! Pools and their participants.

use rusqlite::Connection;

use super::{Error, Result};
use crate::domain::{Pool, User};
use crate::store::{participations, pools, users};

/// What an administrator decides about a pool.
pub struct PoolDetails {
    pub tournament: String,
    /// Only needed when a tournament has several pools.
    pub name: Option<String>,
    pub rewarded_positions: u32,
}

/// Adds a pool, which becomes the one shown by default.
pub fn create(conn: &mut Connection, details: &PoolDetails) -> Result<Pool> {
    let PoolDetails { tournament, name, rewarded_positions } = details;
    let tx = conn.transaction()?;
    if pools::exists(&tx, tournament, name.as_deref())? {
        return Err(Error::PoolExists);
    }
    let pool = pools::create(&tx, tournament, name.as_deref(), *rewarded_positions)?;
    tx.commit()?;
    Ok(pool)
}

/// Changes a pool. Renaming its tournament renames it for the tournament's other pools too.
pub fn update(conn: &mut Connection, id: i64, details: PoolDetails) -> Result<Pool> {
    let tx = conn.transaction()?;
    let before = pools::find(&tx, id)?.ok_or(Error::NotFound)?;
    let pool = Pool {
        id,
        tournament_id: before.tournament_id,
        tournament: details.tournament,
        name: details.name,
        rewarded_positions: details.rewarded_positions,
    };
    let clashes = |other: &Pool| {
        if other.tournament_id == pool.tournament_id {
            other.id != id && other.name == pool.name
        } else {
            other.tournament == pool.tournament
        }
    };
    if pools::all(&tx)?.iter().any(clashes) {
        return Err(Error::PoolExists);
    }
    pools::update(&tx, &pool)?;
    tx.commit()?;
    Ok(pool)
}

/// Marks the user as settled up for the pool, adding them to it if needed, or takes that
/// back. They stay in the pool either way.
pub fn toggle_fin(conn: &mut Connection, pool: &Pool, user_id: i64) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, user_id)?.ok_or(Error::NotFound)?;
    let fin = participations::find(&tx, pool.id, user_id)?.is_some_and(|p| p.fin);
    participations::join(&tx, pool.id, user_id)?;
    participations::set_fin(&tx, pool.id, user_id, !fin)?;
    tx.commit()?;
    Ok(user)
}
