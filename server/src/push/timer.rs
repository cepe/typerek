use std::time::Duration;

use chrono::Utc;
use tokio::time::sleep;

use crate::app::AppState;
use crate::services::reminders::remind;

const INTERVAL_SECS: i64 = 15 * 60;

/// Queues reminders on start-up and then every quarter of an hour.
pub async fn run_schedule(app: AppState) {
    loop {
        if let Err(error) = remind(&mut app.db.lock(), Utc::now()) {
            tracing::error!(%error, "cannot queue match reminders");
        }
        app.outbox_changed.notify_one();
        let wait = INTERVAL_SECS - Utc::now().timestamp().rem_euclid(INTERVAL_SECS);
        sleep(Duration::from_secs(wait.unsigned_abs())).await;
    }
}
