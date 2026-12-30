//! User accounts, from the invitation to the removal.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result, membership};
use crate::auth::Tokens;
use crate::domain::{Pool, Settings, User, Username};
use crate::store::{answers, participations, pool_invitations, pools, users};

/// Adds a user who still has to set a password, and invites them to the pool, if given.
pub fn invite(
    conn: &mut Connection,
    username: &Username,
    pool: Option<&Pool>,
    invited_by: &User,
) -> Result<User> {
    let tx = conn.transaction()?;
    if users::find_by_username(&tx, username.as_str())?.is_some() {
        return Err(Error::UsernameTaken);
    }
    let user = users::invite(&tx, username.as_str(), Some(invited_by.id))?;
    if let Some(pool) = pool {
        pool_invitations::create(&tx, pool.id, user.id)?;
    }
    tx.commit()?;
    Ok(user)
}

/// The users who were invited to the pool but have no password to sign in with, in
/// alphabetical order.
pub fn invited_without_password(conn: &Connection, pool: &Pool) -> rusqlite::Result<Vec<User>> {
    let invited = pool_invitations::of_pool(conn, pool.id)?;
    let mut users = users::all(conn)?;
    users.retain(|user| user.password_digest.is_none() && invited.contains(&user.id));
    Ok(users)
}

/// Someone with a valid invitation.
pub struct Invitee {
    pub user: User,
    /// The pool to join right away. Missing if the invitation is only to the platform, if the
    /// one to the pool was taken back or the pool is over, and for active users, for whom it
    /// is just a password reset.
    pub pool: Option<Pool>,
}

/// Finds out who an invitation is for, and to what.
pub fn invitee(
    conn: &Connection,
    tokens: &Tokens,
    invitation: &str,
    now: DateTime<Utc>,
) -> Result<Invitee> {
    let (user, pool_id) = tokens
        .verify_invitation(invitation, |id| users::find(conn, id))?
        .ok_or(Error::InvalidInvitation)?;
    let pool_id = pool_id.filter(|_| !user.active);
    let mut pool = pool_id.map(|id| pools::find(conn, id)).transpose()?.flatten();
    if let Some(invited_to) = &pool
        && !(pool_invitations::exists(conn, invited_to.id, user.id)?
            && membership::is_open(conn, invited_to, now)?)
    {
        pool = None;
    }
    Ok(Invitee { user, pool })
}

/// Sets the invited user's password and adds them to the pool they were invited to.
pub fn accept_invitation(
    conn: &mut Connection,
    tokens: &Tokens,
    invitation: &str,
    password_digest: &str,
    now: DateTime<Utc>,
) -> Result<User> {
    let tx = conn.transaction()?;
    let Invitee { user, pool } = invitee(&tx, tokens, invitation, now)?;
    let user = users::activate(&tx, user.id, password_digest)?;
    if let Some(pool) = pool {
        pool_invitations::delete(&tx, pool.id, user.id)?;
        participations::join(&tx, pool.id, user.id)?;
    }
    tx.commit()?;
    Ok(user)
}

/// Creates an active administrator, who needs no invitation.
pub fn create_admin(
    conn: &mut Connection,
    username: &Username,
    password_digest: &str,
) -> Result<()> {
    let tx = conn.transaction()?;
    if users::find_by_username(&tx, username.as_str())?.is_some() {
        return Err(Error::UsernameTaken);
    }
    let user = users::invite(&tx, username.as_str(), None)?;
    users::activate(&tx, user.id, password_digest)?;
    users::make_admin(&tx, user.id)?;
    tx.commit()?;
    Ok(())
}

/// Changes the user's settings and returns the result.
pub fn update_settings(
    conn: &mut Connection,
    id: i64,
    change: impl FnOnce(&mut Settings),
) -> Result<Settings> {
    let tx = conn.transaction()?;
    let settings = users::update_settings(&tx, id, change)?;
    tx.commit()?;
    Ok(settings)
}

/// Deletes a user who never placed a bet; the others belong to the history.
pub fn delete(conn: &mut Connection, id: i64) -> Result<()> {
    let tx = conn.transaction()?;
    users::find(&tx, id)?.ok_or(Error::NotFound)?;
    if answers::any_of_user(&tx, id)? {
        return Err(Error::UserHasBets);
    }
    users::delete(&tx, id)?;
    tx.commit()?;
    Ok(())
}
