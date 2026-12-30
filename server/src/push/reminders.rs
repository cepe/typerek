use std::collections::HashSet;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::{Connection, Result};
use tokio::time::sleep;

use super::notification::{Notification, match_url, subscribers};
use crate::app::AppState;
use crate::domain::{Match, Participation, Pool, Settings};
use crate::store::{answers, matches, participations, pools, reminders};

/// A reminder goes out once per window, given in hours before kick-off.
const WINDOWS: [(i64, &str); 3] = [(1, "za godzinę"), (6, "za 6 godzin"), (24, "za 24 godziny")];

const INTERVAL_SECS: i64 = 15 * 60;

/// Queues reminders on start-up and then every quarter of an hour.
pub async fn run_schedule(app: AppState) {
    loop {
        if let Err(error) = remind(&mut app.db.lock(), Utc::now()) {
            tracing::error!(%error, "cannot queue match reminders");
        }
        app.push_signal.wake();
        let wait = INTERVAL_SECS - Utc::now().timestamp().rem_euclid(INTERVAL_SECS);
        sleep(Duration::from_secs(wait.unsigned_abs())).await;
    }
}

/// Queues reminders for participants who have not bet on an upcoming match. Safe to
/// repeat: every covered window is recorded, so nobody is reminded twice.
pub fn remind(conn: &mut Connection, now: DateTime<Utc>) -> Result<()> {
    let tx = conn.transaction()?;
    let willing = subscribers(&tx, Settings::wants_reminders)?;
    for pool in pools::all(&tx)? {
        let mut participants = participations::of_pool(&tx, pool.id)?;
        participants.retain(|participant| willing.contains(&participant.user_id));
        for game in matches::of_tournament(&tx, pool.tournament_id)? {
            if game.start >= now {
                remind_about(&tx, &pool, &game, &participants, now)?;
            }
        }
    }
    tx.commit()
}

fn remind_about(
    conn: &Connection,
    pool: &Pool,
    game: &Match,
    participants: &[Participation],
    now: DateTime<Utc>,
) -> Result<()> {
    let entered =
        || WINDOWS.into_iter().filter(|(hours, _)| game.start - now <= TimeDelta::hours(*hours));
    // Windows are listed closest first, and only the closest one is announced.
    let Some((window, when)) = entered().next() else { return Ok(()) };

    let reminded = reminders::sent(conn, game.id, window)?;
    let bettors: HashSet<i64> =
        answers::of_match(conn, pool.id, game.id)?.iter().map(|answer| answer.user_id).collect();
    let recipients: Vec<&Participation> = participants
        .iter()
        .filter(|p| !reminded.contains(&p.id) && !bettors.contains(&p.user_id))
        .collect();

    for participant in &recipients {
        for (hours, _) in entered() {
            reminders::mark(conn, participant.id, game.id, hours)?;
        }
    }
    // Someone may have bet in another pool of the same tournament.
    let league = pool.name.as_ref().map(|name| format!(" (liga {name})")).unwrap_or_default();
    Notification {
        title: "Niewytypowany mecz",
        body: &format!(
            "{} – {} zaczyna się {when}, a nie masz typu{league}!",
            game.team_a, game.team_b
        ),
        url: &match_url(pool, game),
        expires_at: game.start,
    }
    .enqueue_for(conn, recipients.iter().map(|participant| participant.user_id))
}
