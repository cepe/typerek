//! User accounts, from the invitation to the removal.

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::{Error, Result};
use crate::auth::Tokens;
use crate::domain::{Pool, Settings, User, Username, open_to_newcomers};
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

/// Someone with a valid invitation.
pub struct Invitee {
    pub user: User,
    /// The pool to join. Missing if the invitation was sent before there was any, if the
    /// pool is over, and for active users, for whom it is just a password reset.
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
    if let Some(Pool { tournament_id, .. }) = pool
        && !open_to_newcomers(&matches::of_tournament(conn, tournament_id)?, now)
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
