//! Push subscriptions, the delivery outbox and sent-reminder markers.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, Result, params};

use super::Timestamp;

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

/// A queued message together with everything needed to deliver it.
pub struct Delivery {
    pub id: i64,
    pub subscription_id: i64,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub payload: String,
    pub attempts: u32,
}

/// The user's devices, newest first.
pub fn devices(conn: &Connection, user_id: i64) -> Result<Vec<Device>> {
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

/// Registers a device. An endpoint identifies a browser, so one that is already known
/// moves to the given user.
pub fn subscribe(conn: &Connection, user_id: i64, new: &NewSubscription<'_>) -> Result<()> {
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
    Ok(())
}

pub fn unsubscribe(conn: &Connection, user_id: i64, endpoint: &str) -> Result<()> {
    conn.prepare_cached("DELETE FROM push_subscriptions WHERE user_id = ? AND endpoint = ?")?
        .execute(params![user_id, endpoint])?;
    Ok(())
}

pub fn delete_subscription(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM push_subscriptions WHERE id = ?")?.execute([id])?;
    Ok(())
}

/// Queues a message for every device of the user.
pub fn enqueue(conn: &Connection, user_id: i64, payload: &str) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO push_outbox (subscription_id, payload, next_attempt_at)
         SELECT id, ?2, ?3 FROM push_subscriptions WHERE user_id = ?1",
    )?
    .execute(params![user_id, payload, Timestamp::now()])?;
    Ok(())
}

/// Queued messages whose next delivery attempt is due.
pub fn due(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<Delivery>> {
    conn.prepare_cached(
        "SELECT o.id, o.subscription_id, o.payload, o.attempts, s.endpoint, s.p256dh, s.auth
         FROM push_outbox o JOIN push_subscriptions s ON s.id = o.subscription_id
         WHERE o.next_attempt_at <= ? ORDER BY o.id",
    )?
    .query_map([Timestamp(now)], |row| {
        Ok(Delivery {
            id: row.get("id")?,
            subscription_id: row.get("subscription_id")?,
            endpoint: row.get("endpoint")?,
            p256dh: row.get("p256dh")?,
            auth: row.get("auth")?,
            payload: row.get("payload")?,
            attempts: row.get("attempts")?,
        })
    })?
    .collect()
}

pub fn dequeue(conn: &Connection, delivery_id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM push_outbox WHERE id = ?")?.execute([delivery_id])?;
    Ok(())
}

pub fn retry_at(conn: &Connection, delivery_id: i64, at: DateTime<Utc>) -> Result<()> {
    conn.prepare_cached(
        "UPDATE push_outbox SET attempts = attempts + 1, next_attempt_at = ?2 WHERE id = ?1",
    )?
    .execute(params![delivery_id, Timestamp(at)])?;
    Ok(())
}

/// Users already reminded about the match in the given window.
pub fn reminded(conn: &Connection, match_id: i64, window_hours: i64) -> Result<HashSet<i64>> {
    conn.prepare_cached(
        "SELECT user_id FROM match_reminders WHERE match_id = ? AND window_hours = ?",
    )?
    .query_map([match_id, window_hours], |row| row.get(0))?
    .collect()
}

pub fn mark_reminded(
    conn: &Connection,
    user_id: i64,
    match_id: i64,
    window_hours: i64,
) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO match_reminders (user_id, match_id, window_hours, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4) ON CONFLICT DO NOTHING",
    )?
    .execute(params![user_id, match_id, window_hours, Timestamp::now()])?;
    Ok(())
}
