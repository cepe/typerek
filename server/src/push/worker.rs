use std::time::Duration;

use anyhow::Result;
use chrono::{TimeDelta, Utc};
use futures_util::{FutureExt, StreamExt, stream};
use tokio::sync::{Notify, oneshot};
use tokio::time::timeout;

use super::client::{DeliveryError, PushClient};
use crate::app::{App, AppState};
use crate::store::outbox::{self, Delivery};
use crate::store::subscriptions;

const MAX_ATTEMPTS: u32 = 5;
const POLL_INTERVAL: Duration = Duration::from_mins(1);

/// How many messages are sent at the same time, so that one slow push service does not
/// hold up the others.
const CONCURRENCY: usize = 8;

/// Tells the worker that new messages were queued.
#[derive(Default)]
pub struct WorkerSignal(Notify);

impl WorkerSignal {
    pub fn wake(&self) {
        self.0.notify_one();
    }
}

/// Delivers queued messages as they appear, until `stop` is sent or dropped. Expired
/// ones are discarded, and without VAPID keys all are, so that enabling push later releases no backlog.
pub async fn run_worker(app: AppState, stop: oneshot::Receiver<()>) -> Result<()> {
    let stop = stop.map(|_| ()).shared();
    let client = app.config.vapid.as_ref().map(PushClient::new).transpose()?;
    if client.is_none() {
        tracing::warn!("VAPID_PRIVATE_KEY is not set, push notifications are disabled");
    }
    loop {
        if let Err(error) = deliver_due(&app, client.as_ref(), stop.clone()).await {
            tracing::error!(%error, "cannot process the push outbox");
        }
        tokio::select! {
            () = stop.clone() => return Ok(()),
            // The poll picks up retries; new messages wake the worker at once.
            _ = timeout(POLL_INTERVAL, app.push_signal.0.notified()) => {}
        }
    }
}

/// Once `stop` completes, starts no more deliveries but finishes those under way.
async fn deliver_due(
    app: &App,
    client: Option<&PushClient>,
    stop: impl Future<Output = ()>,
) -> Result<()> {
    let due = outbox::due(&app.db.lock(), Utc::now())?;
    stream::iter(due)
        .take_until(stop)
        .for_each_concurrent(CONCURRENCY, |delivery| async move {
            let outcome = match client {
                Some(client) if delivery.expires_at > Utc::now() => client.deliver(&delivery).await,
                _ => Ok(()),
            };
            if let Err(error) = settle(app, &delivery, outcome) {
                tracing::error!(%error, "cannot record the outcome of a push delivery");
            }
        })
        .await;
    Ok(())
}

fn settle(app: &App, delivery: &Delivery, outcome: Result<(), DeliveryError>) -> Result<()> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    match outcome {
        Ok(()) => outbox::remove(&tx, delivery.id)?,
        Err(DeliveryError::Gone) => subscriptions::expire(&tx, delivery.subscription_id)?,
        Err(DeliveryError::Failed(error)) => {
            let attempt = delivery.attempts + 1;
            tracing::warn!(
                subscription = delivery.subscription_id, attempt, %error, "push delivery failed"
            );
            if attempt >= MAX_ATTEMPTS {
                outbox::remove(&tx, delivery.id)?;
            } else {
                let backoff = TimeDelta::minutes(1 << attempt);
                outbox::retry_at(&tx, delivery.id, Utc::now() + backoff)?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}
