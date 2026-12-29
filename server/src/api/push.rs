use axum::Json as Body;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Json};
use super::validation::{Field, ValidationErrors};
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::domain::{Settings, User};
use crate::push as notifications;
use crate::store::{push, users};

#[derive(Serialize)]
pub struct DeviceView {
    id: i64,
    endpoint: String,
    user_agent: Option<String>,
    created_at: DateTime<Utc>,
}

impl From<push::Device> for DeviceView {
    fn from(device: push::Device) -> Self {
        Self {
            id: device.id,
            endpoint: device.endpoint,
            user_agent: device.user_agent,
            created_at: device.created_at,
        }
    }
}

pub async fn devices(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> ApiResult<Body<Vec<DeviceView>>> {
    let devices = push::devices(&app.db.lock(), user.id)?;
    Ok(Body(devices.into_iter().map(Into::into).collect()))
}

/// The browser's `PushSubscription` with a label for the device.
#[derive(Deserialize)]
pub struct SubscribeRequest {
    subscription: Subscription,
    user_agent: Option<String>,
}

#[derive(Deserialize)]
struct Subscription {
    #[serde(default)]
    endpoint: String,
    #[serde(default)]
    keys: Keys,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Keys {
    p256dh: String,
    auth: String,
}

impl Subscription {
    fn validate(&self) -> ApiResult<()> {
        let mut errors = ValidationErrors::default();
        let fields = [
            ("endpoint", "Endpoint", &self.endpoint),
            ("p256dh", "P256dh", &self.keys.p256dh),
            ("auth", "Auth", &self.keys.auth),
        ];
        for (key, label, value) in fields {
            if value.trim().is_empty() {
                errors.add(Field { key, label }, "nie może być puste");
            }
        }
        errors.into_result()
    }
}

pub async fn subscribe(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(request): Json<SubscribeRequest>,
) -> ApiResult<StatusCode> {
    request.subscription.validate()?;
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    push::subscribe(
        &tx,
        user.id,
        &push::NewSubscription {
            endpoint: &request.subscription.endpoint,
            p256dh: &request.subscription.keys.p256dh,
            auth: &request.subscription.keys.auth,
            user_agent: request.user_agent.as_deref(),
        },
    )?;
    sync_push_enabled(&tx, user)?;
    tx.commit()?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct UnsubscribeRequest {
    endpoint: String,
}

pub async fn unsubscribe(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(request): Json<UnsubscribeRequest>,
) -> ApiResult<StatusCode> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    push::unsubscribe(&tx, user.id, &request.endpoint)?;
    sync_push_enabled(&tx, user)?;
    tx.commit()?;
    Ok(StatusCode::NO_CONTENT)
}

/// Notifications are on for an account exactly while it has a subscribed device.
fn sync_push_enabled(conn: &Connection, user: User) -> rusqlite::Result<()> {
    let push_enabled = !push::devices(conn, user.id)?.is_empty();
    if user.settings.push_enabled == push_enabled {
        return Ok(());
    }
    users::save_settings(conn, user.id, &Settings { push_enabled, ..user.settings })
}

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Announcement {
    title: String,
    body: String,
}

pub async fn broadcast(
    State(app): State<AppState>,
    _: Admin,
    Json(announcement): Json<Announcement>,
) -> ApiResult<StatusCode> {
    let (title, body) = (announcement.title.trim(), announcement.body.trim());
    if title.is_empty() || body.is_empty() {
        return Err(ApiError::Unprocessable("Tytuł i treść są wymagane.".to_owned()));
    }
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    notifications::broadcast(&tx, title, body)?;
    tx.commit()?;
    app.outbox.wake();
    Ok(StatusCode::ACCEPTED)
}

/// Runs the reminder job now instead of waiting for the schedule.
pub async fn remind(State(app): State<AppState>, _: Admin) -> ApiResult<StatusCode> {
    notifications::remind(&mut app.db.lock(), Utc::now())?;
    app.outbox.wake();
    Ok(StatusCode::ACCEPTED)
}
