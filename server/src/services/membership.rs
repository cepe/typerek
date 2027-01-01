//! Who takes part in pools. That is up to administrators and those who may invite people.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result};
use crate::domain::{Pool, User, open_to_newcomers};
use crate::store::{answers, matches, participations, roles, users};

/// Whether the participants of the pool can still change.
pub fn is_open(conn: &Connection, pool: &Pool, now: DateTime<Utc>) -> rusqlite::Result<bool> {
    Ok(open_to_newcomers(&matches::of_tournament(conn, pool.tournament_id)?, now))
}

/// Whether the user may decide who takes part in the pool.
pub fn may_invite(conn: &Connection, pool: &Pool, user: &User) -> rusqlite::Result<bool> {
    Ok(user.admin || roles::inviters(conn, pool.id)?.contains(&user.id))
}

/// Refuses to change the participants of a pool that is over.
pub fn ensure_open(conn: &Connection, pool: &Pool, now: DateTime<Utc>) -> Result<()> {
    if is_open(conn, pool, now)? { Ok(()) } else { Err(Error::PoolOver) }
}

/// Adds someone who has an account, whether or not they have set a password yet.
pub fn add(conn: &mut Connection, pool: &Pool, id: i64, now: DateTime<Utc>) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, id)?.ok_or(Error::NotFound)?;
    ensure_open(&tx, pool, now)?;
    participations::join(&tx, pool.id, id)?;
    tx.commit()?;
    Ok(user)
}

/// Adds all players of another pool, such as the previous edition. Returns how many people
/// that added.
pub fn add_players_of(
    conn: &mut Connection,
    pool: &Pool,
    other: &Pool,
    now: DateTime<Utc>,
) -> Result<usize> {
    let tx = conn.transaction()?;
    ensure_open(&tx, pool, now)?;
    let added = participations::join_players_of(&tx, pool.id, other.id)?;
    tx.commit()?;
    Ok(added)
}

/// Removes a participant who has not placed a bet; the others belong to the history.
pub fn remove(conn: &mut Connection, pool: &Pool, id: i64, now: DateTime<Utc>) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, id)?.ok_or(Error::NotFound)?;
    ensure_open(&tx, pool, now)?;
    if !answers::of_user(&tx, pool.id, id)?.is_empty() {
        return Err(Error::UserHasBets);
    }
    participations::delete(&tx, pool.id, id)?;
    tx.commit()?;
    Ok(user)
}
