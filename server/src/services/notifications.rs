//! Devices and the notifications queued for them. Notifications are saved in the same
//! transaction as the change that caused them, so none is lost or sent in vain.

use std::collections::HashSet;

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::{Connection, Result};
use serde::Serialize;

use crate::domain::{Match, Pool, Score, Settings};
use crate::store::subscriptions::{self, NewSubscription};
use crate::store::{outbox, participations, pools, users};

const NEWS_LIFETIME: TimeDelta = TimeDelta::hours(12);

/// The payload expected by the service worker (`frontend/public/push-sw.js`).
#[derive(Debug, Serialize)]
pub(super) struct Notification<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// Where a click leads.
    pub url: &'a str,
    /// It is not delivered any later than this.
    #[serde(skip)]
    pub expires_at: DateTime<Utc>,
}

impl Notification<'_> {
    /// Queues the notification for the users with the given ids.
    pub(super) fn enqueue_for(
        &self,
        conn: &Connection,
        user_ids: impl IntoIterator<Item = i64>,
    ) -> Result<()> {
        let payload = serde_json::to_string(self)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        user_ids.into_iter().try_for_each(|id| outbox::enqueue(conn, id, &payload, self.expires_at))
    }
}

/// Sends the user's notifications to one more device.
pub fn subscribe(conn: &mut Connection, user_id: i64, device: &NewSubscription<'_>) -> Result<()> {
    let tx = conn.transaction()?;
    subscriptions::save(&tx, user_id, device)?;
    tx.commit()
}

/// Stops sending the user's notifications to the device.
pub fn unsubscribe(conn: &mut Connection, user_id: i64, endpoint: &str) -> Result<()> {
    let tx = conn.transaction()?;
    subscriptions::remove(&tx, user_id, endpoint)?;
    tx.commit()
}

/// Queues an announcement to everyone who opted in.
pub fn broadcast(conn: &mut Connection, title: &str, body: &str) -> Result<()> {
    let tx = conn.transaction()?;
    let recipients = subscribers(&tx, |settings| settings.push_enabled)?;
    Notification { title, body, url: "/", expires_at: Utc::now() + NEWS_LIFETIME }
        .enqueue_for(&tx, recipients)?;
    tx.commit()
}

/// Queues the news that a match result was entered. Every participant who opted in gets
/// it once, bettor or not, since the ranking concerns them all.
pub fn announce_result(conn: &Connection, tournament_id: i64, game: &Match) -> Result<()> {
    let Some(Score { a, b }) = game.score else { return Ok(()) };
    let mut willing = subscribers(conn, Settings::wants_results)?;
    for pool in pools::of_tournament(conn, tournament_id)? {
        let participants = participations::of_pool(conn, pool.id)?;
        let recipients = participants.iter().map(|p| p.user_id).filter(|id| willing.remove(id));
        Notification {
            title: "Wpisano wynik meczu",
            body: &format!("{} {a}–{b} {}. Ranking zaktualizowany.", game.team_a, game.team_b),
            url: &match_url(&pool, game),
            expires_at: Utc::now() + NEWS_LIFETIME,
        }
        .enqueue_for(conn, recipients)?;
    }
    Ok(())
}

/// Ids of the users whose settings meet the condition.
pub(super) fn subscribers(
    conn: &Connection,
    wants: impl Fn(&Settings) -> bool,
) -> Result<HashSet<i64>> {
    let users = users::all(conn)?;
    Ok(users.iter().filter(|user| wants(&user.settings)).map(|user| user.id).collect())
}

pub(super) fn match_url(pool: &Pool, game: &Match) -> String {
    format!("/pools/{}/matches/{}", pool.id, game.id)
}
