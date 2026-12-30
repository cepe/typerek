use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use chrono::{DateTime, Utc};
use reqwest::Url;
use serde::{Deserialize, Serialize};

use super::extract::{Admin, CurrentUser, Json};
use super::validation::{Field, ValidationErrors};
use super::{ApiError, ApiResult};
use crate::app::AppState;
use crate::services::{notifications, reminders};
use crate::store::subscriptions::{self, Device, NewSubscription};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/push/subscriptions", get(devices).post(subscribe).delete(unsubscribe))
        .route("/push/broadcast", post(broadcast))
        .route("/push/reminders", post(remind))
}

#[derive(Serialize)]
pub struct DeviceView {
    id: i64,
    endpoint: String,
    user_agent: Option<String>,
    created_at: DateTime<Utc>,
}

impl From<Device> for DeviceView {
    fn from(device: Device) -> Self {
        Self {
            id: device.id,
            endpoint: device.endpoint,
            user_agent: device.user_agent,
            created_at: device.created_at,
        }
    }
}

async fn devices(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> ApiResult<Json<Vec<DeviceView>>> {
    let devices = subscriptions::of_user(&app.db.lock(), user.id)?;
    Ok(Json(devices.into_iter().map(Into::into).collect()))
}

/// The push services of the browsers. The server calls whatever address a subscription
/// has, so it must not accept arbitrary ones.
const PUSH_SERVICES: [&str; 4] =
    ["fcm.googleapis.com", "push.services.mozilla.com", "push.apple.com", "notify.windows.com"];

fn is_push_service(endpoint: &str) -> bool {
    let Ok(url) = Url::parse(endpoint) else { return false };
    let known = |host: &str| {
        PUSH_SERVICES.iter().any(|service| {
            host.strip_suffix(service).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
    };
    url.scheme() == "https" && url.port().is_none() && url.host_str().is_some_and(known)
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
            errors.require_present(Field { key, label }, value);
        }
        if !self.endpoint.is_empty() && !is_push_service(&self.endpoint) {
            errors.add(Field { key: "endpoint", label: "Endpoint" }, "nie jest obsługiwany");
        }
        errors.into_result()
    }
}

async fn subscribe(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(request): Json<SubscribeRequest>,
) -> ApiResult<StatusCode> {
    request.subscription.validate()?;
    notifications::subscribe(
        &mut app.db.lock(),
        user.id,
        &NewSubscription {
            endpoint: &request.subscription.endpoint,
            p256dh: &request.subscription.keys.p256dh,
            auth: &request.subscription.keys.auth,
            user_agent: request.user_agent.as_deref(),
        },
    )?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct UnsubscribeRequest {
    endpoint: String,
}

async fn unsubscribe(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(request): Json<UnsubscribeRequest>,
) -> ApiResult<StatusCode> {
    notifications::unsubscribe(&mut app.db.lock(), user.id, &request.endpoint)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Announcement {
    title: String,
    body: String,
}

async fn broadcast(
    State(app): State<AppState>,
    _: Admin,
    Json(announcement): Json<Announcement>,
) -> ApiResult<StatusCode> {
    let (title, body) = (announcement.title.trim(), announcement.body.trim());
    if title.is_empty() || body.is_empty() {
        return Err(ApiError::Unprocessable("Tytuł i treść są wymagane.".to_owned()));
    }
    notifications::broadcast(&mut app.db.lock(), title, body)?;
    app.outbox_changed.notify_one();
    Ok(StatusCode::ACCEPTED)
}

/// Runs the reminder job now instead of waiting for the schedule.
async fn remind(State(app): State<AppState>, _: Admin) -> ApiResult<StatusCode> {
    reminders::remind(&mut app.db.lock(), Utc::now())?;
    app.outbox_changed.notify_one();
    Ok(StatusCode::ACCEPTED)
}
