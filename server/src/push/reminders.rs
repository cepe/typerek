use std::collections::HashSet;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::{Connection, Result};
use tokio::time::sleep;

use super::notification::{Notification, match_url};
use crate::app::AppState;
use crate::domain::{Match, User};
use crate::store::{answers, matches, push, users};

/// A reminder goes out once per window, given in hours before kick-off.
const WINDOWS: [(i64, &str); 3] = [(1, "za godzinę"), (6, "za 6 godzin"), (24, "za 24 godziny")];

const INTERVAL_SECS: i64 = 15 * 60;

/// Queues reminders on start-up and then every quarter of an hour.
pub async fn run_schedule(app: AppState) {
    loop {
        if let Err(error) = remind(&mut app.db.lock(), Utc::now()) {
            tracing::error!(%error, "cannot queue match reminders");
        }
        app.outbox.wake();
        let wait = INTERVAL_SECS - Utc::now().timestamp().rem_euclid(INTERVAL_SECS);
        sleep(Duration::from_secs(wait.unsigned_abs())).await;
    }
}

/// Queues reminders for users who have not bet on an upcoming match. Safe to repeat:
/// every covered window is recorded, so nobody is reminded twice.
pub fn remind(conn: &mut Connection, now: DateTime<Utc>) -> Result<()> {
    let tx = conn.transaction()?;
    let mut users = users::all(&tx)?;
    users.retain(|user| user.settings.wants_reminders());
    for game in matches::all(&tx)?.iter().filter(|game| game.start >= now) {
        remind_about(&tx, game, &users, now)?;
    }
    tx.commit()
}

fn remind_about(conn: &Connection, game: &Match, users: &[User], now: DateTime<Utc>) -> Result<()> {
    let entered =
        || WINDOWS.into_iter().filter(|(hours, _)| game.start - now <= TimeDelta::hours(*hours));
    // Windows are listed closest first, and only the closest one is announced.
    let Some((window, when)) = entered().next() else { return Ok(()) };

    let mut covered = push::reminded(conn, game.id, window)?;
    let bettors: HashSet<i64> =
        answers::of_match(conn, game.id)?.iter().map(|answer| answer.user_id).collect();
    covered.extend(bettors);
    let recipients: Vec<&User> = users.iter().filter(|user| !covered.contains(&user.id)).collect();

    for user in &recipients {
        for (hours, _) in entered() {
            push::mark_reminded(conn, user.id, game.id, hours)?;
        }
    }
    Notification {
        title: "Niewytypowany mecz",
        body: &format!("{} – {} zaczyna się {when}, a nie masz typu!", game.team_a, game.team_b),
        url: &match_url(game),
    }
    .enqueue_for(conn, recipients)
}
