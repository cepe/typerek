//! User accounts, from the invitation to the removal.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result};
use crate::auth::Tokens;
use crate::domain::{Settings, User, Username, open_to_newcomers};
use crate::store::{answers, matches, participations, pools, users};

/// Adds a user who still has to accept the invitation.
pub fn invite(conn: &mut Connection, username: &Username, invited_by: &User) -> Result<User> {
    let tx = conn.transaction()?;
    if users::find_by_username(&tx, username.as_str())?.is_some() {
        return Err(Error::UsernameTaken);
    }
    let user = users::invite(&tx, username.as_str(), Some(invited_by.id))?;
    tx.commit()?;
    Ok(user)
}

/// Finds the user an invitation is for.
pub fn invited_user(conn: &Connection, tokens: &Tokens, invitation: &str) -> Result<User> {
    tokens
        .verify_invitation(invitation, |id| users::find(conn, id))?
        .ok_or(Error::InvalidInvitation)
}

/// Sets the invited user's password. New users join the newest pool unless it is over; for
/// active ones this is just a password reset.
pub fn accept_invitation(
    conn: &mut Connection,
    tokens: &Tokens,
    invitation: &str,
    password_digest: &str,
    now: DateTime<Utc>,
) -> Result<User> {
    let tx = conn.transaction()?;
    let invited = invited_user(&tx, tokens, invitation)?;
    let user = users::activate(&tx, invited.id, password_digest)?;
    if !invited.active
        && let Some(pool) = pools::newest(&tx)?
        && open_to_newcomers(&matches::of_tournament(&tx, pool.tournament_id)?, now)
    {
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
