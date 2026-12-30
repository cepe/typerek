//! Signing in, invitations, user management and preferences.

mod common;

use std::net::Ipv4Addr;

use axum::http::{Method, StatusCode};
use chrono::{TimeDelta, Utc};
use common::{Game, PASSWORD, TestApp};
use rusqlite::params;
use serde_json::{Value, json};
use typerek::store::Timestamp;

#[tokio::test]
async fn signs_in_with_valid_credentials_only() {
    let app = TestApp::new();
    let amy = app.user("amy");

    let session = app.login("amy ", PASSWORD).await;
    assert_eq!(session.status, StatusCode::OK);
    assert_eq!(session.json["user"]["id"], amy.id);
    let me = app.request(Method::GET, "/api/v1/me", session.json["token"].as_str(), None).await;
    assert_eq!(me.json["username"], "amy");

    for (username, password) in [("amy", "wrong"), ("ghost", PASSWORD)] {
        let refused = app.login(username, password).await;
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
        assert_eq!(refused.error(), "invalid_credentials");
    }
}

#[tokio::test]
async fn a_user_who_has_not_accepted_the_invitation_cannot_sign_in() {
    let app = TestApp::new();
    let admin = app.admin();
    app.send(Method::POST, "/api/v1/users", &admin, json!({ "username": "newbie" })).await;
    assert_eq!(app.login("newbie", "").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rejects_missing_invalid_expired_and_orphaned_tokens() {
    let app = TestApp::new();
    let amy = app.user("amy");
    let expired = app.state.tokens.issue_access(&amy, Utc::now() - TimeDelta::days(31)).unwrap();
    let orphaned = app.token(&amy);
    app.state.db.lock().execute("DELETE FROM users", []).unwrap();

    for token in [None, Some("garbage"), Some(&*expired), Some(&*orphaned)] {
        for path in ["/me", "/matches", "/bets", "/ranking", "/users", "/me/settings/stats"] {
            let path = format!("/api/v1{path}");
            let response = app.request(Method::GET, &path, token, None).await;
            assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{path} with {token:?}");
        }
    }
}

#[tokio::test]
async fn an_invitation_can_be_accepted_once() {
    let app = TestApp::new();
    let admin = app.admin();
    let invited =
        app.send(Method::POST, "/api/v1/users", &admin, json!({ "username": "newbie" })).await;
    assert_eq!(invited.status, StatusCode::CREATED);
    assert_eq!(invited.json["user"]["active"], false);
    assert_eq!(invited.json["user"]["invited_by"], "admin");
    let token = invited.json["token"].as_str().unwrap();
    assert_eq!(invited.json["url"], format!("http://localhost/invitations/{token}"));

    let path = format!("/api/v1/invitations/{token}");
    let info = app.request(Method::GET, &path, None, None).await;
    assert_eq!(info.json["username"], "newbie");
    assert_eq!(info.json["pool"]["tournament"], "Euro 2028");

    let accept = |password: &str, confirmation: &str| {
        let body = json!({ "password": password, "password_confirmation": confirmation });
        app.request(Method::POST, format!("{path}/accept"), None, Some(body))
    };
    let mismatch = accept(PASSWORD, "nope").await;
    assert_eq!(mismatch.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(mismatch.json["error"]["fields"]["password_confirmation"].is_array());
    let short = accept("abc", "abc").await;
    assert_eq!(short.json["error"]["message"], "Hasło jest za krótkie (przynajmniej 6 znaków)");

    let accepted = accept(PASSWORD, PASSWORD).await;
    assert_eq!(accepted.status, StatusCode::OK);
    assert_eq!(accepted.json["user"]["username"], "newbie");
    assert_eq!(app.login("newbie", PASSWORD).await.status, StatusCode::OK);
    let ranking = app.get("/api/v1/ranking", &admin).await.json;
    assert_eq!(ranking["entries"][1]["user"]["username"], "newbie");

    let reused = accept("another-password", "another-password").await;
    assert_eq!(reused.status, StatusCode::NOT_FOUND);
    assert_eq!(reused.error(), "invalid_token");
}

#[tokio::test]
async fn rejects_blank_and_taken_usernames() {
    let app = TestApp::new();
    let admin = app.admin();
    for (username, message) in
        [("", "Login nie może być puste"), ("admin", "Login zostało już zajęte")]
    {
        let response =
            app.send(Method::POST, "/api/v1/users", &admin, json!({ "username": username })).await;
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(response.json["error"]["message"], message);
        assert!(response.json["error"]["fields"]["username"].is_array());
    }
}

#[tokio::test]
async fn only_admins_manage_users() {
    let app = TestApp::new();
    let (admin, amy, bob) = (app.admin(), app.user("amy"), app.user("bob"));
    let user = format!("/api/v1/users/{}", bob.id);
    let requests = [
        (Method::GET, "/api/v1/users".to_owned()),
        (Method::POST, "/api/v1/users".to_owned()),
        (Method::PATCH, format!("{user}/fin")),
        (Method::POST, format!("{user}/invitation")),
        (Method::DELETE, format!("{user}/invitation")),
        (Method::POST, "/api/v1/users/invite-players".to_owned()),
        (Method::POST, "/api/v1/users/invitation-links".to_owned()),
        (Method::PUT, format!("{user}/roles")),
        (Method::POST, format!("{user}/resend-invitation")),
        (Method::DELETE, user.clone()),
    ];
    for (method, path) in requests {
        let response = app.send(method, &path, &amy, json!({ "username": "x", "from": 1 })).await;
        assert_eq!(response.status, StatusCode::FORBIDDEN, "{path}");
    }

    let listed = app.get("/api/v1/users", &admin).await;
    let names: Vec<_> = listed.json.as_array().unwrap().iter().map(|u| &u["username"]).collect();
    assert_eq!(names, ["admin", "amy", "bob"]);
    // Taking the confirmation back does not remove bob from the tournament.
    for fin in [true, true, false] {
        let body = json!({ "fin": fin });
        let updated = app.send(Method::PATCH, &format!("{user}/fin"), &admin, body).await;
        assert_eq!(updated.json["fin"], fin);
        assert_eq!(app.query("SELECT count(*) FROM participations"), 3);
    }
    let deleted = app.send(Method::DELETE, &user, &admin, Value::Null).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(app.get(&user, &admin).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn taking_back_a_confirmation_keeps_a_player_with_bets() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    app.answer(app.game(&Game::started()), &amy, "tie");
    let path = format!("/api/v1/users/{}/fin", amy.id);
    for fin in [true, false] {
        let updated = app.send(Method::PATCH, &path, &admin, json!({ "fin": fin })).await;
        assert_eq!(updated.json["fin"], fin);
    }
    assert_eq!(app.query("SELECT count(*) FROM answers"), 1);
}

#[tokio::test]
async fn people_can_be_invited_before_there_is_a_tournament() {
    let app = TestApp::new();
    let admin = app.admin();
    app.state.db.lock().execute_batch("DELETE FROM participations; DELETE FROM pools").unwrap();
    let invited =
        app.send(Method::POST, "/api/v1/users", &admin, json!({ "username": "newbie" })).await;
    assert_eq!(invited.status, StatusCode::CREATED);
    let users = app.get("/api/v1/users", &admin).await;
    assert_eq!(
        (&users.json[1]["username"], &users.json[1]["fin"]),
        (&json!("newbie"), &json!(null))
    );
    assert_eq!(app.get("/api/v1/matches", &admin).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_user_who_placed_bets_cannot_be_deleted() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    app.answer(app.game(&Game::started()), &amy, "tie");
    let path = format!("/api/v1/users/{}", amy.id);
    let refused = app.send(Method::DELETE, path, &admin, Value::Null).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(app.query("SELECT count(*) FROM answers"), 1);
}

#[tokio::test]
async fn a_new_invitation_lets_an_active_user_reset_the_password() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let path = format!("/api/v1/users/{}/resend-invitation", amy.id);
    let resent = app.send(Method::POST, path, &admin, Value::Null).await;
    assert_eq!(resent.status, StatusCode::OK);

    let accept = format!("/api/v1/invitations/{}/accept", resent.json["token"].as_str().unwrap());
    let body = json!({ "password": "brand-new", "password_confirmation": "brand-new" });
    let accepted = app.request(Method::POST, accept, None, Some(body)).await;
    assert_eq!(accepted.status, StatusCode::OK);
    assert_eq!(app.login("amy", PASSWORD).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.login("amy", "brand-new").await.status, StatusCode::OK);
}

#[tokio::test]
async fn updates_only_the_given_settings() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    let patch = |settings: Value| {
        app.send(Method::PATCH, "/api/v1/me/settings", &amy, json!({ "settings": settings }))
    };
    let mut expected = json!({
        "drzewko_mode": false, "bet_lock": true, "push_enabled": false, "push_results": true,
        "push_reminders": true, "theme": "light", "favorite_user_ids": [],
        "match_order_by_ranking": false, "virtual_players": false, "seed_strategy": false,
        "rule_strategy": false,
    });
    assert_eq!(patch(json!({ "bet_lock": true })).await.json["settings"], expected);

    expected["theme"] = "auto".into();
    assert_eq!(patch(json!({ "theme": "auto" })).await.json["settings"], expected);
    // Notifications are on as long as a device is subscribed, whatever the client says.
    assert_eq!(patch(json!({ "push_enabled": true })).await.json["settings"], expected);
    assert_eq!(patch(json!({ "theme": "neon" })).await.json["settings"], expected);

    expected["favorite_user_ids"] = json!([bob.id]);
    let ids = json!([bob.id, bob.id, amy.id, 0]);
    assert_eq!(patch(json!({ "favorite_user_ids": ids })).await.json["settings"], expected);
    assert_eq!(app.get("/api/v1/me", &amy).await.json["settings"], expected);
}

#[tokio::test]
async fn counts_enabled_settings() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    app.configure(&amy, |settings| settings.bet_lock = true);
    app.configure(&bob, |settings| {
        settings.bet_lock = true;
        settings.theme = "dark".parse().unwrap();
    });
    let stats = app.get("/api/v1/me/settings/stats", &amy).await;
    assert_eq!(
        stats.json,
        json!({
            "drzewko_mode": 0, "bet_lock": 2, "push_enabled": 0, "match_order_by_ranking": 0,
            "virtual_players": 0, "seed_strategy": 0, "rule_strategy": 0, "theme": 1,
        })
    );
}

#[tokio::test]
async fn nobody_is_added_to_a_tournament_that_is_over() {
    let app = TestApp::new();
    let admin = app.admin();
    let game = app.game(&Game::finished((1, 0)));
    let accept = async |username: &str| {
        let invited =
            app.send(Method::POST, "/api/v1/users", &admin, json!({ "username": username })).await;
        let path = format!("/api/v1/invitations/{}", invited.json["token"].as_str().unwrap());
        let info = app.request(Method::GET, &path, None, None).await.json;
        let body = json!({ "password": PASSWORD });
        let accepted = app.request(Method::POST, path + "/accept", None, Some(body)).await;
        assert_eq!(accepted.status, StatusCode::OK);
        info["pool"]["id"].clone()
    };
    let pool = async || app.get("/api/v1/pools", &admin).await.json[0].clone();

    assert_eq!(accept("on time").await, 1);
    assert_eq!((&pool().await["players"], &pool().await["open"]), (&json!(2), &json!(true)));

    let long_ago = Timestamp(Utc::now() - TimeDelta::days(30));
    app.state
        .db
        .lock()
        .execute("UPDATE matches SET start = ?2 WHERE id = ?1", params![game, long_ago])
        .unwrap();
    assert_eq!(accept("late").await, Value::Null);
    assert_eq!((&pool().await["players"], &pool().await["open"]), (&json!(2), &json!(false)));
}

#[tokio::test]
async fn limits_wrong_passwords_from_one_address() {
    let app = TestApp::new();
    app.user("amy");
    let login = async |peer: Ipv4Addr, forwarded_for: &str, password: &str| {
        let body = json!({ "username": "amy", "password": password });
        let headers = [("x-forwarded-for", forwarded_for)];
        let path = "/api/v1/auth/login";
        app.request_from(peer, &headers, Method::POST, path, None, Some(body)).await
    };
    let (proxy, stranger) = (Ipv4Addr::LOCALHOST, Ipv4Addr::new(192, 0, 2, 9));
    let exhaust = async |peer, spoofed: &dyn Fn(i32) -> String| {
        for attempt in 0..20 {
            let refused = login(peer, &spoofed(attempt), "wrong").await;
            assert_eq!(refused.error(), "invalid_credentials");
        }
    };

    // Through the proxy, only the address that it has added itself counts.
    exhaust(proxy, &|attempt| format!("10.0.0.{attempt}, 192.0.2.1")).await;
    let refused = login(proxy, "192.0.2.1", PASSWORD).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.error(), "too_many_attempts");
    assert_eq!(login(proxy, "192.0.2.2", PASSWORD).await.status, StatusCode::OK);

    // Someone who connects directly cannot pretend to be a proxy.
    exhaust(stranger, &|attempt| format!("10.0.0.{attempt}")).await;
    assert_eq!(login(stranger, "10.0.0.99", PASSWORD).await.error(), "too_many_attempts");
}
