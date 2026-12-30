//! The browsers subscribed to push notifications.

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, Result, params};

use super::{Timestamp, users};

/// A browser that agreed to receive notifications.
pub struct Device {
    pub id: i64,
    pub endpoint: String,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// What the browser hands over when subscribing.
pub struct NewSubscription<'a> {
    pub endpoint: &'a str,
    pub p256dh: &'a str,
    pub auth: &'a str,
    pub user_agent: Option<&'a str>,
}

/// The user's devices, newest first.
pub fn of_user(conn: &Connection, user_id: i64) -> Result<Vec<Device>> {
    conn.prepare_cached(
        "SELECT * FROM push_subscriptions WHERE user_id = ? ORDER BY created_at DESC, id DESC",
    )?
    .query_map([user_id], |row| {
        Ok(Device {
            id: row.get("id")?,
            endpoint: row.get("endpoint")?,
            user_agent: row.get("user_agent")?,
            created_at: row.get::<_, Timestamp>("created_at")?.0,
        })
    })?
    .collect()
}

/// Beyond this many devices, the ones that subscribed longest ago are forgotten.
const MAX_DEVICES: i64 = 10;

/// Registers a device. An endpoint identifies a browser, so one that is already known
/// moves to the given user. Like all changes here, expects to run in a transaction.
pub fn save(conn: &Connection, user_id: i64, new: &NewSubscription<'_>) -> Result<()> {
    let previous_owner: Option<i64> = conn
        .prepare_cached("SELECT user_id FROM push_subscriptions WHERE endpoint = ?")?
        .query_row([new.endpoint], |row| row.get(0))
        .optional()?;
    conn.prepare_cached(
        "INSERT INTO push_subscriptions
             (user_id, endpoint, p256dh, auth, user_agent, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT (endpoint) DO UPDATE
         SET user_id = excluded.user_id, p256dh = excluded.p256dh, auth = excluded.auth,
             user_agent = excluded.user_agent, updated_at = excluded.updated_at",
    )?
    .execute(params![
        user_id,
        new.endpoint,
        new.p256dh,
        new.auth,
        new.user_agent,
        Timestamp::now()
    ])?;
    conn.prepare_cached(
        "DELETE FROM push_subscriptions WHERE user_id = ?1 AND id NOT IN (
             SELECT id FROM push_subscriptions WHERE user_id = ?1
             ORDER BY updated_at DESC, id DESC LIMIT ?2)",
    )?
    .execute([user_id, MAX_DEVICES])?;
    sync_push_enabled(conn, user_id)?;
    previous_owner.map_or(Ok(()), |owner| sync_push_enabled(conn, owner))
}

/// Removes the user's device with the given endpoint, if there is one.
pub fn remove(conn: &Connection, user_id: i64, endpoint: &str) -> Result<()> {
    conn.prepare_cached("DELETE FROM push_subscriptions WHERE user_id = ? AND endpoint = ?")?
        .execute(params![user_id, endpoint])?;
    sync_push_enabled(conn, user_id)
}

/// Removes a device whose subscription has expired.
pub fn expire(conn: &Connection, id: i64) -> Result<()> {
    let owner: Option<i64> = conn
        .prepare_cached("DELETE FROM push_subscriptions WHERE id = ? RETURNING user_id")?
        .query_row([id], |row| row.get(0))
        .optional()?;
    owner.map_or(Ok(()), |owner| sync_push_enabled(conn, owner))
}

/// Notifications are on for an account exactly while it has a subscribed device.
fn sync_push_enabled(conn: &Connection, user_id: i64) -> Result<()> {
    let push_enabled = !of_user(conn, user_id)?.is_empty();
    users::update_settings(conn, user_id, |settings| settings.push_enabled = push_enabled)?;
    Ok(())
}
