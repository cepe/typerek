use rusqlite::{Connection, Result};
use serde::Serialize;

use crate::domain::{Match, Settings, User};
use crate::store::{push, users};

/// The payload expected by the service worker (`frontend/public/push-sw.js`).
#[derive(Debug, Serialize)]
pub(super) struct Notification<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// Where a click leads.
    pub url: &'a str,
}

impl Notification<'_> {
    pub(super) fn enqueue_for<'a>(
        &self,
        conn: &Connection,
        recipients: impl IntoIterator<Item = &'a User>,
    ) -> Result<()> {
        let payload = serde_json::to_string(self)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        recipients.into_iter().try_for_each(|user| push::enqueue(conn, user.id, &payload))
    }
}

/// Queues an announcement to everyone who opted in.
pub fn broadcast(conn: &Connection, title: &str, body: &str) -> Result<()> {
    enqueue_where(conn, |settings| settings.push_enabled, &Notification { title, body, url: "/" })
}

/// Queues the news that a match result was entered. Everyone who opted in gets it,
/// bettor or not, since the ranking concerns them all.
pub fn match_result(conn: &Connection, game: &Match) -> Result<()> {
    let Some((a, b)) = game.score() else { return Ok(()) };
    enqueue_where(
        conn,
        Settings::wants_results,
        &Notification {
            title: "Wpisano wynik meczu",
            body: &format!("{} {a}–{b} {}. Ranking zaktualizowany.", game.team_a, game.team_b),
            url: &match_url(game),
        },
    )
}

pub(super) fn match_url(game: &Match) -> String {
    format!("/matches/{}", game.id)
}

fn enqueue_where(
    conn: &Connection,
    wants: impl Fn(&Settings) -> bool,
    notification: &Notification<'_>,
) -> Result<()> {
    let users = users::all(conn)?;
    notification.enqueue_for(conn, users.iter().filter(|user| wants(&user.settings)))
}
