//! What players may do once an administrator has given them a role.

mod common;

use axum::http::{Method, StatusCode};
use common::{Game, PASSWORD, TestApp};
use serde_json::{Value, json};
use typerek::domain::User;
use typerek::store::users;

async fn grant(app: &TestApp, admin: &User, user: &User, pool: i64, roles: Value) {
    let path = format!("/api/v1/users/{}/roles?pool={pool}", user.id);
    let granted = app.send(Method::PUT, path, admin, roles.clone()).await;
    assert_eq!(granted.status, StatusCode::OK);
    for (role, value) in roles.as_object().unwrap() {
        assert_eq!(&granted.json[role], value);
    }
}

async fn accept(app: &TestApp, invited: &Value) {
    let path = format!("/api/v1/invitations/{}/accept", invited["token"].as_str().unwrap());
    let body = json!({ "password": PASSWORD });
    let accepted = app.request(Method::POST, path, None, Some(body)).await;
    assert_eq!(accepted.status, StatusCode::OK);
}

fn player_count(app: &TestApp, pool: i64) -> i64 {
    app.query(&format!("SELECT count(*) FROM participations WHERE pool_id = {pool}"))
}

#[tokio::test]
async fn an_invitation_leads_to_its_own_league() {
    let app = TestApp::new();
    let admin = app.admin();
    // Newer than the one people are invited to.
    let friends = app.pool("Euro 2028", Some("friends"));

    let body = json!({ "username": "newbie" });
    let invited = app.send(Method::POST, "/api/v1/users?pool=1", &admin, body).await;
    accept(&app, &invited.json).await;
    assert_eq!((player_count(&app, 1), player_count(&app, friends.id)), (2, 0));

    // A new password does not make an active user join anything.
    let id = &invited.json["user"]["id"];
    let path = format!("/api/v1/users/{id}/resend-invitation?pool={}", friends.id);
    let reset = app.send(Method::POST, path, &admin, Value::Null).await;
    let path = format!("/api/v1/invitations/{}", reset.json["token"].as_str().unwrap());
    let info = app.request(Method::GET, path, None, None).await;
    assert_eq!(info.json, json!({ "username": "newbie", "pool": null }));
    accept(&app, &reset.json).await;
    assert_eq!(player_count(&app, friends.id), 0);
}

#[tokio::test]
async fn inviters_run_only_their_own_league() {
    let app = TestApp::new();
    let (admin, amy, bob) = (app.admin(), app.user("amy"), app.user("bob"));
    let friends = app.pool("Euro 2028", Some("friends"));
    grant(&app, &admin, &amy, friends.id, json!({ "inviter": true })).await;
    let former = users::invite(&app.state.db.lock(), "former", None).unwrap();
    // Those who run a league can join it without an invitation.
    let join = format!("/api/v1/pools/{}/join", friends.id);
    assert_eq!(app.send(Method::POST, join, &amy, Value::Null).await.status, StatusCode::OK);

    let body = json!({ "username": "newbie", "fin": true, "from": 1 });
    let requests = [
        (Method::GET, "/api/v1/users".to_owned()),
        (Method::POST, "/api/v1/users".to_owned()),
        (Method::POST, "/api/v1/users/invite-players".to_owned()),
        (Method::POST, format!("/api/v1/users/{}/invitation", bob.id)),
        (Method::DELETE, format!("/api/v1/users/{}/invitation", bob.id)),
        (Method::PATCH, format!("/api/v1/users/{}/fin", amy.id)),
        (Method::POST, format!("/api/v1/users/{}/resend-invitation", former.id)),
    ];
    for (method, path) in requests {
        let send =
            |pool| app.send(method.clone(), format!("{path}?pool={pool}"), &amy, body.clone());
        assert_eq!(send(1).await.status, StatusCode::FORBIDDEN, "{path}");
        assert!(send(friends.id).await.status.is_success(), "{path}");
    }
    // Only amy, as nobody else has accepted yet.
    assert_eq!(player_count(&app, friends.id), 1);

    let pools = app.get("/api/v1/pools", &amy).await.json;
    let rights = |pool: &Value| (pool["can_invite"].clone(), pool["can_manage_matches"].clone());
    assert_eq!(rights(&pools[0]), (json!(true), json!(false)));
    assert_eq!(rights(&pools[1]), (json!(false), json!(false)));

    // The rest stays with administrators.
    let user = format!("/api/v1/users/{}", bob.id);
    let pool = json!({ "tournament": "Euro 2032", "rewarded_positions": 3 });
    let match_ = json!({ "team_a": "A", "team_b": "B", "start": "2028-06-09T19:00:00Z" });
    for (method, path, body) in [
        (Method::DELETE, user.clone(), Value::Null),
        (Method::PUT, format!("{user}/roles"), json!({ "inviter": true })),
        (Method::PUT, format!("/api/v1/users/{}/roles", amy.id), json!({ "scorekeeper": true })),
        (Method::POST, "/api/v1/pools".to_owned(), pool),
        (Method::POST, "/api/v1/matches".to_owned(), match_),
    ] {
        let refused = app.send(method, &path, &amy, body).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{path}");
    }

    grant(&app, &admin, &amy, friends.id, json!({ "inviter": false })).await;
    let path = format!("/api/v1/users?pool={}", friends.id);
    assert_eq!(app.get(path, &amy).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn inviters_cannot_take_over_accounts() {
    let app = TestApp::new();
    let (admin, amy, bob) = (app.admin(), app.user("amy"), app.user("bob"));
    grant(&app, &admin, &amy, 1, json!({ "inviter": true })).await;
    let (former, dormant_admin) = {
        let conn = app.state.db.lock();
        let former = users::invite(&conn, "former", None).unwrap();
        let dormant_admin = users::invite(&conn, "dormant", None).unwrap();
        users::make_admin(&conn, dormant_admin.id).unwrap();
        (former, dormant_admin)
    };
    let resend = |by, user: &User| {
        let path = format!("/api/v1/users/{}/resend-invitation", user.id);
        app.send(Method::POST, path, by, Value::Null)
    };
    for user in [&admin, &bob, &dormant_admin] {
        assert_eq!(resend(&amy, user).await.status, StatusCode::FORBIDDEN);
        assert_eq!(resend(&admin, user).await.status, StatusCode::OK);
    }
    let link = resend(&amy, &former).await;
    assert_eq!(link.status, StatusCode::OK);

    // Nor get a role by accepting somebody else's invitation.
    let path = format!("/api/v1/users/{}/roles", former.id);
    let roles = json!({ "scorekeeper": true });
    let refused = app.send(Method::PUT, &path, &admin, roles.clone()).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    accept(&app, &link.json).await;
    assert_eq!(app.send(Method::PUT, &path, &admin, roles).await.status, StatusCode::OK);
}

#[tokio::test]
async fn scorekeepers_manage_the_matches_of_their_tournament() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let game = app.game(&Game::started());
    let friends = app.pool("Euro 2028", Some("friends"));
    let other = app.pool("World Cup 2030", None);
    let foreign = app.game(&Game::started());
    grant(&app, &admin, &amy, 1, json!({ "scorekeeper": true })).await;

    // The leagues share the matches, so it does not matter which one the request is about.
    let result = json!({ "result_a": 2, "result_b": 1 });
    let path = format!("/api/v1/matches/{game}?pool={}", friends.id);
    let updated = app.send(Method::PUT, path, &amy, result.clone()).await;
    assert_eq!((updated.status, &updated.json["finished"]), (StatusCode::OK, &json!(true)));

    let new = json!({ "team_a": "A", "team_b": "B", "start": "2099-06-09T19:00:00Z" });
    let created = app.send(Method::POST, "/api/v1/matches?pool=1", &amy, new.clone()).await;
    assert_eq!(created.status, StatusCode::CREATED);
    let path = format!("/api/v1/matches/{}?pool=1", created.json["id"]);
    let deleted = app.send(Method::DELETE, path, &amy, Value::Null).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);

    // She does not even know about the other tournament until she takes part.
    let hidden = app.get(format!("/api/v1/matches?pool={}", other.id), &amy).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    app.join(&other, &amy);
    for (method, path, body) in [
        (Method::PUT, format!("/api/v1/matches/{foreign}?pool={}", other.id), result.clone()),
        (Method::POST, format!("/api/v1/matches?pool={}", other.id), new),
        (Method::GET, "/api/v1/users?pool=1".to_owned(), Value::Null),
    ] {
        let refused = app.send(method, &path, &amy, body).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{path}");
    }
    // Another tournament's match cannot be reached through one's own either.
    let path = format!("/api/v1/matches/{foreign}?pool=1");
    assert_eq!(app.send(Method::PUT, path, &amy, result).await.status, StatusCode::NOT_FOUND);
}
