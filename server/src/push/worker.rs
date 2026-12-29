use std::time::Duration;

use anyhow::Result;
use chrono::{TimeDelta, Utc};
use tokio::sync::Notify;
use tokio::time::timeout;

use super::client::{DeliveryError, PushClient};
use crate::app::{App, AppState};
use crate::store::push::{self, Delivery};

const MAX_ATTEMPTS: u32 = 5;
const POLL_INTERVAL: Duration = Duration::from_mins(1);

/// Signals the worker that new messages were queued.
#[derive(Default)]
pub struct Outbox(Notify);

impl Outbox {
    pub fn wake(&self) {
        self.0.notify_one();
    }
}

/// Delivers queued messages as they appear. Without VAPID keys they are discarded, so
/// that enabling push later does not release a backlog.
pub async fn run_worker(app: AppState) -> Result<()> {
    let client = app.config.vapid.as_ref().map(PushClient::new).transpose()?;
    if client.is_none() {
        tracing::warn!("VAPID_PRIVATE_KEY is not set, push notifications are disabled");
    }
    loop {
        if let Err(error) = deliver_due(&app, client.as_ref()).await {
            tracing::error!(%error, "cannot process the push outbox");
        }
        // The poll picks up retries; new messages wake the worker at once.
        let _ = timeout(POLL_INTERVAL, app.outbox.0.notified()).await;
    }
}

async fn deliver_due(app: &App, client: Option<&PushClient>) -> Result<()> {
    let due = push::due(&app.db.lock(), Utc::now())?;
    for delivery in due {
        let outcome = match client {
            Some(client) => client.deliver(&delivery).await,
            None => Ok(()),
        };
        settle(app, &delivery, outcome)?;
    }
    Ok(())
}

fn settle(app: &App, delivery: &Delivery, outcome: Result<(), DeliveryError>) -> Result<()> {
    let conn = app.db.lock();
    match outcome {
        Ok(()) => push::dequeue(&conn, delivery.id)?,
        Err(DeliveryError::Gone) => push::delete_subscription(&conn, delivery.subscription_id)?,
        Err(DeliveryError::Failed(error)) => {
            let attempt = delivery.attempts + 1;
            tracing::warn!(
                subscription = delivery.subscription_id, attempt, %error, "push delivery failed"
            );
            if attempt >= MAX_ATTEMPTS {
                push::dequeue(&conn, delivery.id)?;
            } else {
                let backoff = TimeDelta::minutes(1 << attempt);
                push::retry_at(&conn, delivery.id, Utc::now() + backoff)?;
            }
        }
    }
    Ok(())
}
