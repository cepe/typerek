//! User accounts, from the invitation to the removal.

use std::collections::HashSet;

use rusqlite::Connection;

use super::{Error, Result};
use crate::auth::Tokens;
use crate::domain::{Pool, Settings, User, Username};
use crate::store::{answers, participations, users};

/// Adds a user who still has to set a password, and adds them to the pool, if given.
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
        participations::join(&tx, pool.id, user.id)?;
    }
    tx.commit()?;
    Ok(user)
}

/// The participants who have no password to sign in with, in alphabetical order.
pub fn players_without_password(conn: &Connection, pool: &Pool) -> rusqlite::Result<Vec<User>> {
    let players = participations::of_pool(conn, pool.id)?;
    let players: HashSet<i64> = players.into_iter().map(|player| player.user_id).collect();
    let mut users = users::all(conn)?;
    users.retain(|user| user.password_digest.is_none() && players.contains(&user.id));
    Ok(users)
}

/// Finds out who an invitation is for. For active users it is a password reset.
pub fn invitee(conn: &Connection, tokens: &Tokens, invitation: &str) -> Result<User> {
    tokens
        .verify_invitation(invitation, |id| users::find(conn, id))?
        .ok_or(Error::InvalidInvitation)
}

/// Sets the invited user's password.
pub fn accept_invitation(
    conn: &mut Connection,
    tokens: &Tokens,
    invitation: &str,
    password_digest: &str,
) -> Result<User> {
    let tx = conn.transaction()?;
    let user = invitee(&tx, tokens, invitation)?;
    let user = users::activate(&tx, user.id, password_digest)?;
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
