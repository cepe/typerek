//! Push subscriptions, reminders and delivery to a stand-in push service.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::routing::post;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use chrono::{TimeDelta, Utc};
use common::{Game, TestApp};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use typerek::config::Vapid;
use typerek::domain::User;
use typerek::push;
use typerek::services::reminders;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::{Generate, sec1::ToSec1Point};

const QUEUED: &str = "SELECT count(*) FROM push_outbox";
const REMINDED: &str = "SELECT count(*) FROM match_reminders";
const AUTH: [u8; 16] = [7; 16];

fn endpoint(name: &str) -> String {
    format!("https://updates.push.services.mozilla.com/{name}")
}

/// Points the subscriptions at the stand-in, which the API would not accept.
fn redirect_subscriptions(app: &TestApp, service: &str) {
    app.state
        .db
        .lock()
        .execute(
            "UPDATE push_subscriptions SET endpoint = replace(endpoint, ?1, ?2)",
            [endpoint(""), format!("{service}/")],
        )
        .unwrap();
}

async fn subscribe(app: &TestApp, user: &User, endpoint: &str, key: &SecretKey) {
    let public_key = key.public_key().as_affine().to_sec1_point(false);
    let body = json!({
        "subscription": {
            "endpoint": endpoint,
            "keys": {
                "p256dh": BASE64_URL_SAFE_NO_PAD.encode(public_key.as_bytes()),
                "auth": BASE64_URL_SAFE_NO_PAD.encode(AUTH),
            },
        },
        "user_agent": "test",
    });
    let response = app.send(Method::POST, "/api/v1/push/subscriptions", user, body).await;
    assert_eq!(response.status, StatusCode::NO_CONTENT);
}

async fn subscriber(app: &TestApp, name: &str) -> User {
    let user = app.user(name);
    let endpoint = format!("https://updates.push.services.mozilla.com/{name}");
    subscribe(app, &user, &endpoint, &SecretKey::generate()).await;
    app.reload(user.id)
}

fn remind(app: &TestApp) {
    reminders::remind(&mut app.state.db.lock(), Utc::now()).unwrap();
}

#[tokio::test]
async fn only_known_push_services_can_be_subscribed() {
    let app = TestApp::new();
    let amy = app.user("amy");
    for endpoint in [
        "http://fcm.googleapis.com/fcm/send/x",
        "https://127.0.0.1/x",
        "https://evilfcm.googleapis.com.example.com/x",
        "https://notpush.apple.com/x",
        "https://fcm.googleapis.com:8000/x",
    ] {
        let body = json!({ "subscription": {
            "endpoint": endpoint, "keys": { "p256dh": "x", "auth": "x" } } });
        let refused = app.send(Method::POST, "/api/v1/push/subscriptions", &amy, body).await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY, "{endpoint}");
    }
    let key = SecretKey::generate();
    for i in 0..12 {
        subscribe(&app, &amy, &endpoint(&i.to_string()), &key).await;
    }
    let devices = app.get("/api/v1/push/subscriptions", &amy).await.json;
    assert_eq!(devices.as_array().unwrap().len(), 10);
    assert_eq!(devices[0]["endpoint"], endpoint("11"));
}

#[tokio::test]
async fn an_account_has_push_enabled_while_any_device_is_subscribed() {
    let app = TestApp::new();
    let amy = app.user("amy");
    let key = SecretKey::generate();
    for endpoint in [
        "https://updates.push.services.mozilla.com/1",
        "https://updates.push.services.mozilla.com/2",
    ] {
        subscribe(&app, &amy, endpoint, &key).await;
    }
    let devices = app.get("/api/v1/push/subscriptions", &amy).await.json;
    assert_eq!(devices[0]["endpoint"], "https://updates.push.services.mozilla.com/2");
    assert_eq!(devices.as_array().unwrap().len(), 2);

    for (endpoint, enabled) in [
        ("https://updates.push.services.mozilla.com/1", true),
        ("https://updates.push.services.mozilla.com/2", false),
    ] {
        assert!(app.reload(amy.id).settings.push_enabled);
        let body = json!({ "endpoint": endpoint });
        app.send(Method::DELETE, "/api/v1/push/subscriptions", &amy, body).await;
        assert_eq!(app.reload(amy.id).settings.push_enabled, enabled);
    }
}

#[tokio::test]
async fn a_device_moves_to_whoever_subscribed_last() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    for user in [&amy, &bob] {
        subscribe(
            &app,
            user,
            "https://updates.push.services.mozilla.com/1",
            &SecretKey::generate(),
        )
        .await;
    }
    assert_eq!(app.query("SELECT user_id FROM push_subscriptions"), bob.id);
    assert!(!app.reload(amy.id).settings.push_enabled);
    assert!(app.reload(bob.id).settings.push_enabled);
}

#[tokio::test]
async fn announces_a_result_once() {
    let app = TestApp::new();
    let admin = app.admin();
    subscriber(&app, "amy").await;
    let bob = subscriber(&app, "bob").await;
    app.configure(&bob, |settings| settings.push_results = false);

    let path = format!("/api/v1/matches/{}", app.game(&Game::started()));
    for result_a in [2, 3] {
        let body = json!({ "result_a": result_a, "result_b": 1 });
        app.send(Method::PUT, &path, &admin, body).await;
        assert_eq!(app.query(QUEUED), 1);
    }
}

#[tokio::test]
async fn only_admins_broadcast() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), subscriber(&app, "amy").await);
    let send = |user, title| {
        let body = json!({ "title": title, "body": "Treść" });
        app.send(Method::POST, "/api/v1/push/broadcast", user, body)
    };
    assert_eq!(send(&amy, "Cześć").await.status, StatusCode::FORBIDDEN);
    assert_eq!(send(&admin, " ").await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(app.query(QUEUED), 0);
    assert_eq!(send(&admin, "Cześć").await.status, StatusCode::ACCEPTED);
    assert_eq!(app.query(QUEUED), 1);
}

#[tokio::test]
async fn reminds_once_per_window_about_matches_without_a_bet() {
    let app = TestApp::new();
    let (_amy, bob) = (subscriber(&app, "amy").await, subscriber(&app, "bob").await);
    let quiet = subscriber(&app, "quiet").await;
    app.configure(&quiet, |settings| settings.push_reminders = false);
    app.user("no devices");
    app.game(&Game::started());
    app.game(&Game::upcoming());
    let game = app.game(&Game::starting_in(TimeDelta::hours(23)));
    app.answer(game, &bob, "tie");

    for _ in 0..2 {
        remind(&app);
        assert_eq!((app.query(QUEUED), app.query(REMINDED)), (1, 1));
    }

    let start = typerek::store::Timestamp(Utc::now() + TimeDelta::minutes(50));
    let sql = "UPDATE matches SET start = ?1 WHERE id = ?2";
    app.state.db.lock().execute(sql, rusqlite::params![start, game]).unwrap();
    remind(&app);
    // The skipped 6h window is recorded too, so only the closest one is announced.
    assert_eq!((app.query(QUEUED), app.query(REMINDED)), (2, 3));

    // A postponed match is announced anew.
    let admin = app.admin();
    let start = Utc::now() + TimeDelta::hours(23);
    let path = format!("/api/v1/matches/{game}");
    app.send(Method::PUT, path, &admin, json!({ "start": start })).await;
    remind(&app);
    assert_eq!((app.query(QUEUED), app.query(REMINDED)), (3, 1));
}

#[tokio::test]
async fn only_participants_are_reminded() {
    let app = TestApp::new();
    let amy = subscriber(&app, "amy").await;
    let next = app.pool("World Cup 2030", None);
    app.game(&Game::starting_in(TimeDelta::hours(23)));
    remind(&app);
    assert_eq!(app.query(QUEUED), 0);
    app.join(&next, &amy);
    remind(&app);
    assert_eq!(app.query(QUEUED), 1);
    let url = format!("SELECT payload LIKE '%\"/pools/{}/matches/%' FROM push_outbox", next.id);
    assert_eq!(app.query(&url), 1);
}

#[tokio::test]
async fn a_player_of_two_pools_hears_about_a_result_once() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), subscriber(&app, "amy").await);
    let second = app.pool("Euro 2028", Some("friends"));
    app.join(&second, &amy);
    let path = format!("/api/v1/matches/{}", app.game(&Game::started()));
    app.send(Method::PUT, path, &admin, json!({ "result_a": 1, "result_b": 0 })).await;
    assert_eq!(app.query(QUEUED), 1);
}

#[tokio::test]
async fn admins_send_reminders_on_demand() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), subscriber(&app, "amy").await);
    app.game(&Game::starting_in(TimeDelta::hours(5)));
    let send = |user| app.send(Method::POST, "/api/v1/push/reminders", user, Value::Null);
    assert_eq!(send(&amy).await.status, StatusCode::FORBIDDEN);
    assert_eq!(app.query(QUEUED), 0);
    assert_eq!(send(&admin).await.status, StatusCode::ACCEPTED);
    assert_eq!(app.query(QUEUED), 1);
}

/// Runs the delivery worker until the query returns 1.
async fn deliver_until(app: &TestApp, settled: &str) {
    let (stop, stopped) = oneshot::channel();
    let worker = tokio::spawn(push::run_worker(app.state.clone(), stopped));
    for _ in 0..200 {
        if app.query(settled) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(stop);
    worker.await.unwrap().unwrap();
    assert_eq!(app.query(settled), 1);
}

#[tokio::test]
async fn gives_up_after_repeated_failures() {
    let app = app_with_vapid();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let (service, received) = push_service().await;
    subscribe(&app, &amy, &endpoint("500"), &SecretKey::generate()).await;
    redirect_subscriptions(&app, &service);
    let body = json!({ "title": "Cześć", "body": "Test" });
    app.send(Method::POST, "/api/v1/push/broadcast", &admin, body).await;
    for attempt in 1..5 {
        deliver_until(&app, &format!("SELECT attempts = {attempt} FROM push_outbox")).await;
        // The next attempt is not due yet; pretend the time has come.
        let sql = "UPDATE push_outbox SET next_attempt_at = '2000-01-01 00:00:00.000000'";
        assert_eq!(
            app.query("SELECT next_attempt_at > strftime('%Y-%m-%d %H:%M:%S') FROM push_outbox"),
            1
        );
        app.state.db.lock().execute(sql, []).unwrap();
    }
    deliver_until(&app, "SELECT count(*) = 0 FROM push_outbox").await;
    assert_eq!(received.lock().unwrap().len(), 5);
    assert_eq!(app.query("SELECT count(*) FROM push_subscriptions"), 1);
}

#[tokio::test]
async fn does_not_deliver_stale_news() {
    let app = app_with_vapid();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let (service, received) = push_service().await;
    subscribe(&app, &amy, &endpoint("201"), &SecretKey::generate()).await;
    redirect_subscriptions(&app, &service);
    let body = json!({ "title": "Cześć", "body": "Test" });
    app.send(Method::POST, "/api/v1/push/broadcast", &admin, body).await;
    let expire = "UPDATE push_outbox SET expires_at = '2000-01-01 00:00:00.000000'";
    app.state.db.lock().execute(expire, []).unwrap();
    deliver_until(&app, "SELECT count(*) = 0 FROM push_outbox").await;
    assert!(received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn stops_without_working_through_the_backlog() {
    let app = app_with_vapid();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let (service, _) = push_service().await;
    subscribe(&app, &amy, &endpoint("201"), &SecretKey::generate()).await;
    redirect_subscriptions(&app, &service);
    for _ in 0..3 {
        let body = json!({ "title": "Cześć", "body": "Test" });
        app.send(Method::POST, "/api/v1/push/broadcast", &admin, body).await;
    }
    let (stop, stopped) = oneshot::channel();
    drop(stop);
    push::run_worker(app.state.clone(), stopped).await.unwrap();
    assert_eq!(app.query(QUEUED), 3);
}

#[tokio::test]
async fn discards_messages_without_vapid_keys() {
    let app = TestApp::new();
    let admin = app.admin();
    subscriber(&app, "amy").await;
    let body = json!({ "title": "Cześć", "body": "Test" });
    app.send(Method::POST, "/api/v1/push/broadcast", &admin, body).await;
    assert_eq!(app.query(QUEUED), 1);
    deliver_until(&app, "SELECT count(*) = 0 FROM push_outbox").await;
    assert!(app.reload(2).settings.push_enabled);
}

fn app_with_vapid() -> TestApp {
    let private_key = push::generate_key();
    TestApp::with_vapid(Some(Vapid { private_key, subject: "mailto:a@b.c".into() }))
}

type Received = Arc<Mutex<Vec<(HeaderMap, Bytes)>>>;

/// Accepts messages like a push service would: `/201` delivers, `/410` has expired.
async fn push_service() -> (String, Received) {
    async fn receive(
        Path(status): Path<u16>,
        State(received): State<Received>,
        headers: HeaderMap,
        body: Bytes,
    ) -> StatusCode {
        received.lock().unwrap().push((headers, body));
        StatusCode::from_u16(status).unwrap()
    }
    let received = Received::default();
    let router = Router::new().route("/{status}", post(receive)).with_state(received.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    (address, received)
}

#[tokio::test]
async fn delivers_encrypted_messages_and_forgets_expired_devices() {
    let app = app_with_vapid();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let (service, received) = push_service().await;
    let key = SecretKey::generate();
    for status in [201, 410, 500] {
        subscribe(&app, &amy, &endpoint(&status.to_string()), &key).await;
    }
    redirect_subscriptions(&app, &service);

    let body = json!({ "title": "Cześć", "body": "Test" });
    app.send(Method::POST, "/api/v1/push/broadcast", &admin, body).await;
    deliver_until(&app, "SELECT count(*) = 1 AND min(attempts) = 1 FROM push_outbox").await;

    // Delivered, forgotten, and kept for a retry, respectively.
    assert_eq!(app.query("SELECT count(*) FROM push_subscriptions"), 2);
    let received = received.lock().unwrap();
    assert_eq!(received.len(), 3);
    let (headers, body) = &received[0];
    assert_eq!(headers["content-encoding"], "aes128gcm");
    assert!(headers["authorization"].to_str().unwrap().starts_with("vapid t="));
    let message = web_push_native::decrypt(body.to_vec(), &key, &AUTH).unwrap();
    let message: Value = serde_json::from_slice(&message).unwrap();
    assert_eq!(message, json!({ "title": "Cześć", "body": "Test", "url": "/" }));
}

#[tokio::test]
async fn tells_signed_in_users_the_key_to_subscribe_with() {
    let app = app_with_vapid();
    let key = app.get("/api/v1/me", &app.user("amy")).await.json["vapid_public_key"].clone();
    let key = BASE64_URL_SAFE_NO_PAD.decode(key.as_str().unwrap()).unwrap();
    let private = app.state.config.vapid.as_ref().unwrap().private_key.as_str();
    let private = SecretKey::from_slice(&BASE64_URL_SAFE_NO_PAD.decode(private).unwrap()).unwrap();
    assert_eq!(key, private.public_key().to_sec1_point(false).as_bytes());

    let app = TestApp::new();
    let me = app.get("/api/v1/me", &app.user("amy")).await.json;
    assert_eq!(me["vapid_public_key"], json!(null));
}
