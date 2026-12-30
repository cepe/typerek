//! How people get into pools: only by accepting an invitation, except for those who may
//! invite themselves.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result};
use crate::domain::{Pool, User, open_to_newcomers};
use crate::store::{matches, participations, pool_invitations, roles, users};

/// Whether people can still be invited to the pool and join it.
pub fn is_open(conn: &Connection, pool: &Pool, now: DateTime<Utc>) -> rusqlite::Result<bool> {
    Ok(open_to_newcomers(&matches::of_tournament(conn, pool.tournament_id)?, now))
}

/// Whether the user may invite people to the pool.
pub fn may_invite(conn: &Connection, pool: &Pool, user: &User) -> rusqlite::Result<bool> {
    Ok(user.admin || roles::inviters(conn, pool.id)?.contains(&user.id))
}

fn ensure_open(conn: &Connection, pool: &Pool, now: DateTime<Utc>) -> Result<()> {
    if is_open(conn, pool, now)? { Ok(()) } else { Err(Error::PoolOver) }
}

/// Invites someone who has an account, whether or not they have set a password yet.
pub fn invite(conn: &mut Connection, pool: &Pool, id: i64, now: DateTime<Utc>) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, id)?.ok_or(Error::NotFound)?;
    ensure_open(&tx, pool, now)?;
    pool_invitations::create(&tx, pool.id, id)?;
    tx.commit()?;
    Ok(user)
}

/// Invites all players of another pool, such as the previous edition. Returns how many
/// people that added.
pub fn invite_players_of(
    conn: &mut Connection,
    pool: &Pool,
    other: &Pool,
    now: DateTime<Utc>,
) -> Result<usize> {
    let tx = conn.transaction()?;
    ensure_open(&tx, pool, now)?;
    let invited = pool_invitations::create_for_players_of(&tx, pool.id, other.id)?;
    tx.commit()?;
    Ok(invited)
}

/// Takes back an invitation that has not been accepted yet.
pub fn withdraw(conn: &mut Connection, pool: &Pool, id: i64) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, id)?.ok_or(Error::NotFound)?;
    pool_invitations::delete(&tx, pool.id, id)?;
    tx.commit()?;
    Ok(user)
}

/// Makes the user a participant, by their own choice.
pub fn join(conn: &mut Connection, pool: &Pool, user: &User, now: DateTime<Utc>) -> Result<()> {
    let tx = conn.transaction()?;
    ensure_open(&tx, pool, now)?;
    let invited = pool_invitations::delete(&tx, pool.id, user.id)?;
    if !invited && !may_invite(&tx, pool, user)? {
        return Err(Error::NotInvited);
    }
    participations::join(&tx, pool.id, user.id)?;
    tx.commit()?;
    Ok(())
}

pub fn decline(conn: &Connection, pool: &Pool, user: &User) -> Result<()> {
    pool_invitations::delete(conn, pool.id, user.id)?;
    Ok(())
}
