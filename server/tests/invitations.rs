//! Invitations to the platform, and who takes part in its leagues.

mod common;

use axum::http::{Method, StatusCode};
use chrono::{TimeDelta, Utc};
use common::{Game, PASSWORD, Response, TestApp};
use serde_json::{Value, json};
use typerek::domain::User;
use typerek::store::{Timestamp, participations, pools, roles, users};

async fn change(app: &TestApp, method: Method, by: &User, user: &User, pool: i64) -> Response {
    let path = format!("/api/v1/users/{}/participation?pool={pool}", user.id);
    app.send(method, path, by, Value::Null).await
}

/// Whether the user takes part in a pool; `None` if they cannot see it.
async fn joined(app: &TestApp, user: &User, id: i64) -> Option<bool> {
    let pools = app.get("/api/v1/pools", user).await.json;
    let pool = pools.as_array().unwrap().iter().find(|pool| pool["id"] == id)?;
    pool["joined"].as_bool()
}

async fn accept(app: &TestApp, token: &str) -> i64 {
    let path = format!("/api/v1/invitations/{token}/accept");
    let accepted =
        app.request(Method::POST, path, None, Some(json!({ "password": PASSWORD }))).await;
    assert_eq!(accepted.status, StatusCode::OK);
    accepted.json["user"]["id"].as_i64().unwrap()
}

#[tokio::test]
async fn administrators_decide_who_plays_in_a_league() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let friends = app.pool("Euro 2028", Some("friends")).id;
    assert_eq!(joined(&app, &amy, friends).await, None);
    // Payments are for those who play.
    let fin = format!("/api/v1/users/{}/fin?pool={friends}", amy.id);
    let refused = app.send(Method::PATCH, fin, &admin, json!({ "fin": true })).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Adding twice changes nothing.
    for _ in 0..2 {
        let added = change(&app, Method::PUT, &admin, &amy, friends).await;
        assert_eq!((&added.json["fin"], &added.json["has_bets"]), (&json!(false), &json!(false)));
    }
    assert_eq!(joined(&app, &amy, friends).await, Some(true));
    let removed = change(&app, Method::DELETE, &admin, &amy, friends).await;
    assert_eq!(removed.json["fin"], json!(null));
    assert_eq!(joined(&app, &amy, friends).await, None);
    assert_eq!(joined(&app, &amy, 1).await, Some(true));
}

#[tokio::test]
async fn a_player_with_bets_stays_in_the_league() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let game = app.game(&Game::upcoming());
    app.answer(game, &amy, "tie");
    let friends = app.pool("Euro 2028", Some("friends"));
    app.join(&friends, &amy);
    let refused = change(&app, Method::DELETE, &admin, &amy, 1).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(app.query("SELECT count(*) FROM answers"), 1);
    // It is about the bets in the same league only.
    let removed = change(&app, Method::DELETE, &admin, &amy, friends.id).await;
    assert_eq!(removed.status, StatusCode::OK);
    let users = app.get("/api/v1/users?pool=1", &admin).await.json;
    assert_eq!((&users[0]["has_bets"], &users[1]["has_bets"]), (&json!(false), &json!(true)));
}

#[tokio::test]
async fn an_invitation_to_the_platform_leads_to_no_league() {
    let app = TestApp::new();
    let admin = app.admin();
    let body = json!({ "username": "newbie", "to_pool": false });
    let invited = app.send(Method::POST, "/api/v1/users", &admin, body).await.json;
    assert_eq!(invited["user"]["fin"], json!(null));
    let newbie = app.reload(accept(&app, invited["token"].as_str().unwrap()).await);
    assert_eq!(app.get("/api/v1/pools", &newbie).await.json, json!([]));
    assert_eq!(app.get("/api/v1/matches", &newbie).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn players_do_not_find_out_about_strangers() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    app.pool("World Cup 2030", None);
    let bob = app.user("bob");
    let status = async |viewer, path: String| app.get(path, viewer).await.status;
    let career = |user: &User| format!("/api/v1/users/{}/career", user.id);
    let profile = |user: &User| format!("/api/v1/users/{}?pool=1", user.id);
    for path in [career(&bob), profile(&bob)] {
        assert_eq!(status(&amy, path.clone()).await, StatusCode::NOT_FOUND);
        assert_eq!(status(&admin, path).await, StatusCode::OK);
    }
    for path in [career(&admin), profile(&admin), career(&amy)] {
        assert_eq!(status(&amy, path).await, StatusCode::OK);
    }
}

#[tokio::test]
async fn everyone_from_the_previous_edition_can_be_added_at_once() {
    let app = TestApp::new();
    let (admin, bob) = (app.admin(), app.user("bob"));
    // Someone from an old edition who has never set a password, and has a new name since.
    let former = users::invite(&app.state.db.lock(), "former", None).unwrap();
    let old = pools::find(&app.state.db.lock(), 1).unwrap().unwrap();
    app.join(&old, &former);
    users::rename(&app.state.db.lock(), former.id, "renamed").unwrap();
    let next = app.pool("World Cup 2030", None);
    app.join(&next, &bob);

    let path = format!("/api/v1/users/add-players?pool={}", next.id);
    let add = || app.send(Method::POST, &path, &admin, json!({ "from": 1 }));
    // Without bob, who plays already.
    assert_eq!(add().await.json, json!({ "added": 2 }));
    assert_eq!(add().await.json, json!({ "added": 0 }));
    let player = participations::find(&app.state.db.lock(), next.id, former.id).unwrap();
    assert_eq!(player.unwrap().username, "renamed");
}

#[tokio::test]
async fn links_for_everyone_without_a_password_come_at_once() {
    let app = TestApp::new();
    let (admin, amy, bob) = (app.admin(), app.user("amy"), app.user("bob"));
    let old = pools::find(&app.state.db.lock(), 1).unwrap().unwrap();
    let next = app.pool("World Cup 2030", None);
    let [zoe, former, dormant, stranger] = ["zoe", "former", "dormant", "stranger"]
        .map(|name| users::invite(&app.state.db.lock(), name, None).unwrap());
    {
        let conn = app.state.db.lock();
        roles::set_inviter(&conn, next.id, amy.id, true).unwrap();
        users::make_admin(&conn, dormant.id).unwrap();
    }
    app.join(&old, &stranger);
    for user in [&bob, &zoe, &former, &dormant] {
        app.join(&next, user);
    }
    let links = async |by| {
        let path = format!("/api/v1/users/invitation-links?pool={}", next.id);
        app.send(Method::POST, path, by, Value::Null).await.json.as_array().unwrap().clone()
    };
    let names = |links: &[Value]| -> Vec<String> {
        links.iter().map(|link| link["user"]["username"].as_str().unwrap().to_owned()).collect()
    };
    // Bob has a password, and the stranger plays elsewhere. Only an administrator may let
    // someone into an administrator's account.
    assert_eq!(names(&links(&admin).await), ["dormant", "former", "zoe"]);
    let links_of_amy = links(&amy).await;
    assert_eq!(names(&links_of_amy), ["former", "zoe"]);
    for (link, user) in links_of_amy.iter().zip([&former, &zoe]) {
        let token = link["url"].as_str().unwrap().rsplit('/').next().unwrap();
        assert_eq!(accept(&app, token).await, user.id);
    }
    assert!(links(&amy).await.is_empty());
}

#[tokio::test]
async fn the_players_of_a_tournament_that_is_over_stay_the_same() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let next = app.pool("World Cup 2030", None);
    let game = app.game(&Game::finished((1, 0)));
    assert_eq!(change(&app, Method::PUT, &admin, &amy, next.id).await.status, StatusCode::OK);
    let long_ago = Timestamp(Utc::now() - TimeDelta::days(30));
    app.state
        .db
        .lock()
        .execute("UPDATE matches SET start = ?2 WHERE id = ?1", rusqlite::params![game, long_ago])
        .unwrap();
    for (method, user) in [(Method::DELETE, &amy), (Method::PUT, &admin)] {
        let refused = change(&app, method, &admin, user, next.id).await;
        assert_eq!(refused.json["error"]["message"], "Ten turniej już się skończył.");
    }
    // No account is made either, as the person would be missing from the tournament.
    let uri = format!("/api/v1/users?pool={}", next.id);
    let body = json!({ "username": "late", "to_pool": true });
    let refused = app.send(Method::POST, &uri, &admin, body).await;
    assert_eq!(refused.json["error"]["message"], "Ten turniej już się skończył.");
    assert!(users::find_by_username(&app.state.db.lock(), "late").unwrap().is_none());
    assert_eq!(joined(&app, &amy, next.id).await, Some(true));
}
