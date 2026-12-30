use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Result, Row, ToSql, params};

use super::Timestamp;
use crate::domain::{Settings, User, collation_key};

impl ToSql for Settings {
    fn to_sql(&self, target: Assign) -> Result<()> {
        serde_json::to_string(self)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?
            .to_sql(target)
    }
}

impl FromSql for Settings {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_str(value.as_str()?).map_err(FromSqlError::other)
    }
}

fn from_row(row: &Row<'_>) -> Result<User> {
    Ok(User {
        id: row.get("id")?,
        username: row.get("username")?,
        password_digest: row.get("password_digest")?,
        admin: row.get("admin")?,
        invited_by_id: row.get("invited_by_id")?,
        active: row.get::<_, Option<Timestamp>>("invitation_accepted_at")?.is_some(),
        settings: row.get("settings")?,
        created_at: row.get::<_, Timestamp>("created_at")?.0,
    })
}

pub fn find(conn: &Connection, id: i64) -> Result<Option<User>> {
    conn.prepare_cached("SELECT * FROM users WHERE id = ?")?.query_row([id], from_row).optional()
}

pub fn find_by_username(conn: &Connection, username: &str) -> Result<Option<User>> {
    conn.prepare_cached("SELECT * FROM users WHERE username = ?")?
        .query_row([username], from_row)
        .optional()
}

/// Every user in alphabetical order.
pub fn all(conn: &Connection) -> Result<Vec<User>> {
    let mut users: Vec<User> = conn
        .prepare_cached("SELECT * FROM users")?
        .query_map([], from_row)?
        .collect::<Result<_>>()?;
    users.sort_by_cached_key(|user| collation_key(&user.username));
    Ok(users)
}

/// Adds a user who still has to accept the invitation.
pub fn invite(conn: &Connection, username: &str, invited_by: Option<i64>) -> Result<User> {
    conn.prepare_cached(
        "INSERT INTO users (username, invited_by_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?3) RETURNING *",
    )?
    .query_row(params![username, invited_by, Timestamp::now()], from_row)
}

/// Brings back a deleted user under their old id, without a password.
pub fn restore(conn: &Connection, id: i64, username: &str) -> Result<User> {
    conn.prepare_cached(
        "INSERT INTO users (id, username, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)
         RETURNING *",
    )?
    .query_row(params![id, username, Timestamp::now()], from_row)
}

/// Sets the password and marks the invitation as accepted.
pub fn activate(conn: &Connection, id: i64, password_digest: &str) -> Result<User> {
    conn.prepare_cached(
        "UPDATE users
         SET password_digest = ?2, invitation_accepted_at = ?3, updated_at = ?3
         WHERE id = ?1 RETURNING *",
    )?
    .query_row(params![id, password_digest, Timestamp::now()], from_row)
}

pub fn make_admin(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached("UPDATE users SET admin = 1, updated_at = ?2 WHERE id = ?1")?
        .execute(params![id, Timestamp::now()])?;
    Ok(())
}

pub fn rename(conn: &Connection, id: i64, username: &str) -> Result<()> {
    conn.prepare_cached("UPDATE users SET username = ?2, updated_at = ?3 WHERE id = ?1")?
        .execute(params![id, username, Timestamp::now()])?;
    Ok(())
}

/// Makes everyone who has marked the user `old` as a favorite have `new` instead.
pub fn replace_favorite(conn: &Connection, old: i64, new: i64) -> Result<()> {
    for user in all(conn)? {
        if user.settings.favorite_user_ids.contains(&old) {
            update_settings(conn, user.id, |settings| {
                let ids = &mut settings.favorite_user_ids;
                let known = user.id == new || ids.contains(&new);
                ids.retain(|&id| id != old);
                if !known {
                    ids.push(new);
                }
            })?;
        }
    }
    Ok(())
}

/// Changes the user's settings and returns the result. Expects to run in a transaction.
pub fn update_settings(
    conn: &Connection,
    id: i64,
    change: impl FnOnce(&mut Settings),
) -> Result<Settings> {
    let mut settings: Settings = conn
        .prepare_cached("SELECT settings FROM users WHERE id = ?")?
        .query_row([id], |row| row.get(0))?;
    change(&mut settings);
    conn.prepare_cached("UPDATE users SET settings = ?2, updated_at = ?3 WHERE id = ?1")?
        .execute(params![id, settings, Timestamp::now()])?;
    Ok(settings)
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM users WHERE id = ?")?.execute([id])?;
    Ok(())
}
