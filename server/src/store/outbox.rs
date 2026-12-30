//! Push messages waiting for delivery.

use chrono::{DateTime, Utc};
use rusqlite::{Connection, Result, params};

use super::Timestamp;

/// A queued message together with everything needed to deliver it.
pub struct Delivery {
    pub id: i64,
    pub subscription_id: i64,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub payload: String,
    pub attempts: u32,
    pub expires_at: DateTime<Utc>,
}

/// Queues a message for every device of the user.
pub fn enqueue(
    conn: &Connection,
    user_id: i64,
    payload: &str,
    expires_at: DateTime<Utc>,
) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO push_outbox (subscription_id, payload, next_attempt_at, expires_at)
         SELECT id, ?2, ?3, ?4 FROM push_subscriptions WHERE user_id = ?1",
    )?
    .execute(params![user_id, payload, Timestamp::now(), Timestamp(expires_at)])?;
    Ok(())
}

/// Queued messages whose next delivery attempt is due.
pub fn due(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<Delivery>> {
    conn.prepare_cached(
        "SELECT o.id, o.subscription_id, o.payload, o.attempts, o.expires_at,
                s.endpoint, s.p256dh, s.auth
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
            expires_at: row.get::<_, Timestamp>("expires_at")?.0,
        })
    })?
    .collect()
}

pub fn remove(conn: &Connection, delivery_id: i64) -> Result<()> {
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
