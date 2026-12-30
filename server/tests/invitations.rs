//! Invitations to the platform and to its leagues.

mod common;

use axum::http::{Method, StatusCode};
use chrono::{TimeDelta, Utc};
use common::{Game, PASSWORD, Response, TestApp};
use serde_json::{Value, json};
use typerek::domain::User;
use typerek::store::{Timestamp, pool_invitations, roles, users};

async fn post(app: &TestApp, user: &User, path: String) -> Response {
    app.send(Method::POST, path, user, Value::Null).await
}

/// What the user can see: whether they take part and whether they are invited.
async fn pool(app: &TestApp, user: &User, id: i64) -> Option<(bool, bool)> {
    let pools = app.get("/api/v1/pools", user).await.json;
    let pool = pools.as_array().unwrap().iter().find(|pool| pool["id"] == id)?;
    Some((pool["joined"].as_bool().unwrap(), pool["invited"].as_bool().unwrap()))
}

async fn accept(app: &TestApp, invited: &Value) -> Value {
    let path = format!("/api/v1/invitations/{}/accept", invited["token"].as_str().unwrap());
    let accepted =
        app.request(Method::POST, path, None, Some(json!({ "password": PASSWORD }))).await;
    assert_eq!(accepted.status, StatusCode::OK);
    accepted.json["user"]["id"].clone()
}

#[tokio::test]
async fn players_choose_whether_to_join_a_league() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let friends = app.pool("Euro 2028", Some("friends")).id;
    let act = |action| post(&app, &amy, format!("/api/v1/pools/{friends}/{action}"));
    let invite =
        || post(&app, &admin, format!("/api/v1/users/{}/invitation?pool={friends}", amy.id));

    assert_eq!(pool(&app, &amy, friends).await, None);
    assert_eq!(act("join").await.status, StatusCode::NOT_FOUND);

    assert_eq!(invite().await.json["invited"], true);
    assert_eq!(pool(&app, &amy, friends).await, Some((false, true)));
    // Payments are for those who play.
    let fin = format!("/api/v1/users/{}/fin?pool={friends}", amy.id);
    let refused = app.send(Method::PATCH, fin, &admin, json!({ "fin": true })).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);

    assert_eq!(act("decline").await.status, StatusCode::NO_CONTENT);
    assert_eq!(pool(&app, &amy, friends).await, None);

    invite().await;
    let path = format!("/api/v1/users/{}/invitation?pool={friends}", amy.id);
    let withdrawn = app.send(Method::DELETE, path, &admin, Value::Null).await;
    assert_eq!(withdrawn.json["invited"], false);
    assert_eq!(act("join").await.status, StatusCode::NOT_FOUND);

    invite().await;
    assert_eq!(act("join").await.status, StatusCode::OK);
    assert_eq!(pool(&app, &amy, friends).await, Some((true, false)));
    // There is nothing left to invite her to.
    assert_eq!(invite().await.json["invited"], false);
}

#[tokio::test]
async fn an_invitation_to_the_platform_leads_to_no_league() {
    let app = TestApp::new();
    let admin = app.admin();
    let body = json!({ "username": "newbie", "to_pool": false });
    let invited = app.send(Method::POST, "/api/v1/users", &admin, body).await.json;
    assert_eq!((&invited["pool"], &invited["user"]["invited"]), (&json!(null), &json!(false)));
    let newbie = accept(&app, &invited).await.as_i64().unwrap();
    let newbie = app.reload(newbie);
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
async fn a_withdrawn_invitation_makes_the_link_lead_to_the_platform_only() {
    let app = TestApp::new();
    let admin = app.admin();
    let body = json!({ "username": "newbie" });
    let invited = app.send(Method::POST, "/api/v1/users", &admin, body).await.json;
    assert_eq!(invited["pool"]["id"], 1);
    let path = format!("/api/v1/users/{}/invitation", invited["user"]["id"]);
    app.send(Method::DELETE, path, &admin, Value::Null).await;
    let newbie = accept(&app, &invited).await.as_i64().unwrap();
    assert_eq!(pool(&app, &app.reload(newbie), 1).await, None);
}

#[tokio::test]
async fn everyone_from_the_previous_edition_can_be_invited_at_once() {
    let app = TestApp::new();
    let (admin, amy, bob) = (app.admin(), app.user("amy"), app.user("bob"));
    // Someone from an old edition who has never set a password.
    let former = users::invite(&app.state.db.lock(), "former", None).unwrap();
    let next = app.pool("World Cup 2030", None);
    {
        let old = typerek::store::pools::find(&app.state.db.lock(), 1).unwrap().unwrap();
        app.join(&old, &former);
    }
    app.join(&next, &bob);

    let path = format!("/api/v1/users/invite-players?pool={}", next.id);
    let invite = || app.send(Method::POST, &path, &admin, json!({ "from": 1 }));
    // Without bob, who plays already.
    assert_eq!(invite().await.json, json!({ "invited": 3 }));
    assert_eq!(invite().await.json, json!({ "invited": 0 }));
    assert_eq!(pool(&app, &amy, next.id).await, Some((false, true)));
    assert_eq!(pool(&app, &bob, next.id).await, Some((true, false)));

    // The link of the former player leads right to the league.
    let path = format!("/api/v1/users/{}/resend-invitation?pool={}", former.id, next.id);
    let link = post(&app, &admin, path).await.json;
    assert_eq!(link["pool"]["id"], next.id);
    accept(&app, &link).await;
    assert_eq!(pool(&app, &app.reload(former.id), next.id).await, Some((true, false)));
}

#[tokio::test]
async fn links_for_everyone_without_a_password_come_at_once() {
    let app = TestApp::new();
    let (admin, amy, bob) = (app.admin(), app.user("amy"), app.user("bob"));
    let next = app.pool("World Cup 2030", None).id;
    let invited = {
        let conn = app.state.db.lock();
        roles::set_inviter(&conn, next, amy.id, true).unwrap();
        let [zoe, former, dormant] =
            ["zoe", "former", "dormant"].map(|name| users::invite(&conn, name, None).unwrap());
        users::make_admin(&conn, dormant.id).unwrap();
        // Invited, but to the other league.
        let stranger = users::invite(&conn, "stranger", None).unwrap();
        pool_invitations::create(&conn, 1, stranger.id).unwrap();
        for user in [&bob, &zoe, &former, &dormant] {
            pool_invitations::create(&conn, next, user.id).unwrap();
        }
        [former, zoe]
    };
    let links = async |by| {
        let path = format!("/api/v1/users/invitation-links?pool={next}");
        post(&app, by, path).await.json.as_array().unwrap().clone()
    };
    let names = |links: &[Value]| -> Vec<String> {
        links.iter().map(|link| link["user"]["username"].as_str().unwrap().to_owned()).collect()
    };
    // Bob has a password, and the stranger is invited elsewhere. Only an administrator may let
    // someone into an administrator's account.
    assert_eq!(names(&links(&admin).await), ["dormant", "former", "zoe"]);
    let links_of_amy = links(&amy).await;
    assert_eq!(names(&links_of_amy), ["former", "zoe"]);

    for (link, user) in links_of_amy.iter().zip(&invited) {
        let token = link["url"].as_str().unwrap().rsplit('/').next().unwrap();
        assert_eq!(accept(&app, &json!({ "token": token })).await, user.id);
        assert_eq!(pool(&app, &app.reload(user.id), next).await, Some((true, false)));
    }
    assert!(links(&amy).await.is_empty());
}

#[tokio::test]
async fn nobody_joins_a_tournament_that_is_over() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let next = app.pool("World Cup 2030", None).id;
    let game = app.game(&Game::finished((1, 0)));
    let path = format!("/api/v1/users/{}/invitation?pool={next}", amy.id);
    assert_eq!(post(&app, &admin, path.clone()).await.status, StatusCode::OK);
    let long_ago = Timestamp(Utc::now() - TimeDelta::days(30));
    app.state
        .db
        .lock()
        .execute("UPDATE matches SET start = ?2 WHERE id = ?1", rusqlite::params![game, long_ago])
        .unwrap();
    for (user, path) in [(&amy, format!("/api/v1/pools/{next}/join")), (&admin, path)] {
        let refused = post(&app, user, path).await;
        assert_eq!(refused.json["error"]["message"], "Ten turniej już się skończył.");
    }
    assert_eq!(pool(&app, &amy, next).await, Some((false, false)));
}
