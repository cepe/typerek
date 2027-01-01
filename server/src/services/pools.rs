//! Pools and their participants.

use rusqlite::Connection;

use super::{Error, Result};
use crate::domain::{Pool, User};
use crate::store::{answers, participations, pools, roles, users};

/// What an administrator decides about a pool.
pub struct PoolDetails {
    pub tournament: String,
    /// Only needed when a tournament has several pools.
    pub name: Option<String>,
    pub rewarded_positions: u32,
}

/// Adds a pool, together with its tournament unless that exists already.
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

/// Deletes a pool in which nobody has placed a bet, and the tournament with its last pool.
pub fn delete(conn: &mut Connection, id: i64) -> Result<()> {
    let tx = conn.transaction()?;
    let pool = pools::find(&tx, id)?.ok_or(Error::NotFound)?;
    if answers::any_in_pool(&tx, id)? {
        return Err(Error::PoolHasBets);
    }
    pools::delete(&tx, &pool)?;
    tx.commit()?;
    Ok(())
}

/// Roles to give to a user (`true`) or take away (`false`).
pub struct RoleChanges {
    /// Inviting people to the pool.
    pub inviter: Option<bool>,
    /// Managing the matches of the pool's tournament.
    pub scorekeeper: Option<bool>,
}

/// Changes what the user may do. Only those who have set a password can be given a role:
/// otherwise it would go to whoever gets hold of their invitation.
pub fn change_roles(
    conn: &mut Connection,
    pool: &Pool,
    user_id: i64,
    changes: &RoleChanges,
) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, user_id)?.ok_or(Error::NotFound)?;
    let granting = [changes.inviter, changes.scorekeeper].contains(&Some(true));
    if granting && user.password_digest.is_none() {
        return Err(Error::NotActivated);
    }
    if let Some(granted) = changes.inviter {
        roles::set_inviter(&tx, pool.id, user_id, granted)?;
    }
    if let Some(granted) = changes.scorekeeper {
        roles::set_scorekeeper(&tx, pool.tournament_id, user_id, granted)?;
    }
    tx.commit()?;
    Ok(user)
}

/// Records whether a participant has settled up for the pool.
pub fn set_fin(conn: &mut Connection, pool: &Pool, user_id: i64, fin: bool) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, user_id)?.ok_or(Error::NotFound)?;
    participations::find(&tx, pool.id, user_id)?.ok_or(Error::NotInPool)?;
    participations::set_fin(&tx, pool.id, user_id, fin)?;
    tx.commit()?;
    Ok(user)
}
