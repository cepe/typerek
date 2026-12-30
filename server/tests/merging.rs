//! Merging accounts of one person, and separating them again.

mod common;

use axum::http::{Method, StatusCode};
use chrono::{TimeDelta, Utc};
use common::{Game, Response, TestApp};
use serde_json::json;
use typerek::domain::User;
use typerek::store::{pool_invitations, roles, users};

async fn merge(app: &TestApp, admin: &User, kept: &User, removed: &User) -> Response {
    let path = format!("/api/v1/users/{}/merges", kept.id);
    app.send(Method::POST, path, admin, json!({ "removed": removed.id })).await
}

async fn undo(app: &TestApp, admin: &User, kept: &User) -> Response {
    let path = format!("/api/v1/users/{}/merges", kept.id);
    let id = &app.get(format!("{path}/latest"), admin).await.json["id"];
    app.send(Method::DELETE, format!("{path}/{id}"), admin, json!(null)).await
}

fn id_of(app: &TestApp, username: &str) -> i64 {
    users::find_by_username(&app.state.db.lock(), username).unwrap().unwrap().id
}

/// An account without a password.
fn invited(app: &TestApp, username: &str) -> User {
    users::invite(&app.state.db.lock(), username, None).unwrap()
}

/// `old` played in 2028 and has no password, `new` played in 2032.
fn two_editions(app: &TestApp) -> (User, User) {
    let old = invited(app, "old");
    let first = app.pool("Mundial 2030", None);
    app.join(&first, &old);
    app.answer(app.game(&Game::finished((1, 0))), &old, "win_a");
    app.pool("Euro 2032", None);
    let new = app.user("new");
    app.answer(app.game(&Game::finished((1, 0))), &new, "tie");
    (old, new)
}

#[tokio::test]
async fn merged_account_has_both_histories_and_rankings_stay() {
    let app = TestApp::new();
    let admin = app.admin();
    let (old, new) = two_editions(&app);
    let ranking = "/api/v1/ranking?pool=2";
    let before = app.get(ranking, &admin).await.json;

    // Asked to keep the account without a password, it keeps the other one.
    let path = format!("/api/v1/users/{}/merge-plan?with={}", old.id, new.id);
    let plan = app.get(&path, &admin).await.json;
    assert_eq!(plan["kept"]["id"], new.id);
    assert_eq!(plan["username"], "new");
    assert_eq!(plan["can_swap"], false);
    assert_eq!(merge(&app, &admin, &old, &new).await.status, StatusCode::UNPROCESSABLE_ENTITY);

    assert_eq!(merge(&app, &admin, &new, &old).await.json["username"], "new");
    let career = app.get(format!("/api/v1/users/{}/career", new.id), &admin).await.json;
    assert_eq!(career["seasons"].as_array().unwrap().len(), 2);
    assert_eq!(career["seasons"][1]["username"], "old");
    let after = app.get(ranking, &admin).await.json;
    assert_eq!(after["entries"][0]["points"], before["entries"][0]["points"]);
    assert_eq!(after["entries"][0]["user"]["username"], "old");
    assert_eq!(app.login("new", common::PASSWORD).await.status, StatusCode::OK);
    assert_eq!(app.query("SELECT count(*) FROM users WHERE username = 'old'"), 0);

    undo(&app, &admin, &new).await;
    assert_eq!(app.get(ranking, &admin).await.json, before);
}

#[tokio::test]
async fn name_comes_from_the_newest_edition_and_undo_restores_everything() {
    let app = TestApp::new();
    let admin = app.admin();
    let kept = app.user("first");
    app.pool("Euro 2032", None);
    let removed = app.user("second");
    let friend = app.user("friend");
    app.configure(&friend, |settings| settings.favorite_user_ids = vec![removed.id]);
    let next = app.pool("Mundial 2034", None);
    {
        let conn = app.state.db.lock();
        pool_invitations::create(&conn, next.id, removed.id).unwrap();
        roles::set_inviter(&conn, next.id, removed.id, true).unwrap();
        roles::set_scorekeeper(&conn, next.tournament_id, removed.id, true).unwrap();
        conn.execute("UPDATE users SET invited_by_id = ? WHERE id = ?", [removed.id, kept.id])
            .unwrap();
    }

    assert_eq!(merge(&app, &admin, &kept, &removed).await.json["username"], "second");
    assert_eq!(app.reload(friend.id).settings.favorite_user_ids, [kept.id]);
    assert_eq!(app.reload(kept.id).invited_by_id, None);
    {
        let conn = app.state.db.lock();
        assert!(pool_invitations::exists(&conn, next.id, kept.id).unwrap());
        assert!(roles::inviters(&conn, next.id).unwrap().contains(&kept.id));
        assert!(roles::scorekeepers(&conn, next.tournament_id).unwrap().contains(&kept.id));
    }

    assert_eq!(undo(&app, &admin, &kept).await.json["username"], "second");
    let restored = app.reload(id_of(&app, "second"));
    assert!(restored.password_digest.is_none());
    assert_eq!(app.reload(kept.id).username, "first");
    assert_eq!(app.reload(kept.id).invited_by_id, Some(restored.id));
    {
        let conn = app.state.db.lock();
        assert!(pool_invitations::exists(&conn, next.id, restored.id).unwrap());
        assert!(!pool_invitations::exists(&conn, next.id, kept.id).unwrap());
        // Whoever gets hold of the invitation would get the roles too.
        assert!(roles::inviters(&conn, next.id).unwrap().is_empty());
        assert!(roles::scorekeepers(&conn, next.tournament_id).unwrap().is_empty());
    }
    let sql = format!(
        "SELECT count(*) FROM participations WHERE pool_id = 2 AND user_id = {}",
        restored.id
    );
    assert_eq!(app.query(&sql), 1);
    assert_eq!(undo(&app, &admin, &kept).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn two_people_are_not_merged_but_a_participation_without_bets_does_not_matter() {
    let app = TestApp::new();
    let admin = app.admin();
    let (a, b) = (app.user("a"), app.user("b"));
    let game = app.game(&Game::upcoming());
    app.answer(game, &b, "tie");
    app.state
        .db
        .lock()
        .execute("UPDATE participations SET fin = 1 WHERE user_id = ?", [a.id])
        .unwrap();

    // The bets are those of the account that goes away.
    assert_eq!(merge(&app, &admin, &a, &b).await.status, StatusCode::OK);
    let bets = "SELECT count(*) FROM answers JOIN participations p ON p.id = participation_id WHERE fin AND username = 'b'";
    assert_eq!(app.query(bets), 1);
    assert_eq!(undo(&app, &admin, &a).await.status, StatusCode::OK);
    assert_eq!(app.query(bets), 0);
    assert_eq!(app.query("SELECT fin FROM participations WHERE username = 'a'"), 1);

    let b = app.reload(id_of(&app, "b"));
    app.answer(game, &a, "tie");
    let refused = merge(&app, &admin, &a, &b).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(refused.json["error"]["message"].as_str().unwrap().contains("Euro 2028"));
    assert_eq!(merge(&app, &admin, &a, &a).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn merges_of_merged_accounts_are_undone_one_by_one() {
    let app = TestApp::new();
    let admin = app.admin();
    let (a, b, c) = (app.user("a"), app.user("b"), app.user("c"));
    merge(&app, &admin, &b, &c).await;
    merge(&app, &admin, &a, &b).await;

    assert_eq!(undo(&app, &admin, &a).await.json["username"], "b");
    let b = app.reload(id_of(&app, "b"));
    assert_eq!(undo(&app, &admin, &a).await.status, StatusCode::NOT_FOUND);
    // Someone else got the name in the meantime.
    let other = invited(&app, "c");
    assert_eq!(undo(&app, &admin, &b).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    users::delete(&app.state.db.lock(), other.id).unwrap();
    assert_eq!(undo(&app, &admin, &b).await.json["username"], "c");
}

#[tokio::test]
async fn only_administrators_merge_and_their_accounts_stay() {
    let app = TestApp::new();
    let admin = app.admin();
    let (a, b) = (app.user("a"), app.user("b"));
    {
        let conn = app.state.db.lock();
        roles::set_inviter(&conn, 1, a.id, true).unwrap();
        roles::set_scorekeeper(&conn, 1, a.id, true).unwrap();
    }
    assert_eq!(merge(&app, &a, &a, &b).await.status, StatusCode::FORBIDDEN);
    let plan = format!("/api/v1/users/{}/merge-plan?with={}", a.id, b.id);
    assert_eq!(app.get(&plan, &a).await.status, StatusCode::FORBIDDEN);
    assert_eq!(
        app.get(format!("/api/v1/users/{}/merges/latest", a.id), &a).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.send(Method::DELETE, format!("/api/v1/users/{}/merges/1", a.id), &a, json!(null))
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    let plan =
        app.get(format!("/api/v1/users/{}/merge-plan?with={}", a.id, admin.id), &admin).await;
    assert_eq!(plan.json["kept"]["id"], admin.id);
    assert_eq!(merge(&app, &admin, &a, &admin).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    users::make_admin(&app.state.db.lock(), a.id).unwrap();
    assert_eq!(merge(&app, &admin, &a, &admin).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn undo_brings_back_invitations_that_the_merge_made_needless() {
    let app = TestApp::new();
    let admin = app.admin();
    let played_by_a = app.pool("Mundial 2030", None);
    let a = app.user("a");
    let played_by_b = app.pool("Euro 2032", None);
    let b = app.user("b");
    let both = app.pool("Mundial 2034", None);
    let invitations =
        [(played_by_b.id, a.id), (played_by_a.id, b.id), (both.id, a.id), (both.id, b.id)];
    for (pool, user) in invitations {
        pool_invitations::create(&app.state.db.lock(), pool, user).unwrap();
    }

    assert_eq!(merge(&app, &admin, &a, &b).await.status, StatusCode::OK);
    assert_eq!(app.query("SELECT count(*) FROM pool_invitations"), 1);
    assert_eq!(undo(&app, &admin, &a).await.json["id"], b.id);
    for (pool, user) in invitations {
        assert!(pool_invitations::exists(&app.state.db.lock(), pool, user).unwrap());
    }
}

#[tokio::test]
async fn participation_dropped_in_a_later_merge_returns_to_its_owner() {
    let app = TestApp::new();
    let admin = app.admin();
    let (a, c) = (app.user("a"), app.user("c"));
    app.answer(app.game(&Game::upcoming()), &a, "tie");
    app.pool("Mundial 2030", None);
    let b = app.user("b");
    for (kept, removed) in [(&b, &c), (&a, &b)] {
        assert_eq!(merge(&app, &admin, kept, removed).await.status, StatusCode::OK);
    }
    assert_eq!(undo(&app, &admin, &a).await.json["id"], b.id);
    assert_eq!(undo(&app, &admin, &b).await.json["id"], c.id);
    assert_eq!(app.query("SELECT user_id FROM participations WHERE username = 'c'"), c.id);
    assert_eq!(app.query("SELECT count(*) FROM participations WHERE username = 'c'"), 1);
}

#[tokio::test]
async fn session_of_the_removed_account_ends_for_good() {
    let app = TestApp::new();
    let admin = app.admin();
    let (a, b) = (app.user("a"), app.user("b"));
    let token = app.token(&b);
    let me = async || app.request(Method::GET, "/api/v1/me", Some(&token), None).await.status;
    assert_eq!(me().await, StatusCode::OK);
    merge(&app, &admin, &a, &b).await;
    assert_eq!(me().await, StatusCode::UNAUTHORIZED);
    undo(&app, &admin, &a).await;
    assert_eq!(me().await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn invitation_used_before_the_merge_stays_void_after_undo() {
    let app = TestApp::new();
    let admin = app.admin();
    let (a, b) = (app.user("a"), invited(&app, "b"));
    app.state.db.lock().execute("UPDATE users SET created_at = '2026-01-01 00:00:00'", []).unwrap();
    let hour_ago = Utc::now() - TimeDelta::hours(1);
    let token = app.state.tokens.issue_invitation(&b, None, hour_ago).unwrap();
    let path = format!("/api/v1/invitations/{token}");
    assert_eq!(app.request(Method::GET, &path, None, None).await.status, StatusCode::OK);
    merge(&app, &admin, &a, &b).await;
    undo(&app, &admin, &a).await;
    assert_eq!(app.request(Method::GET, &path, None, None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn username_follows_the_bets_when_both_are_in_the_newest_edition() {
    let app = TestApp::new();
    let admin = app.admin();
    let (a, b) = (app.user("a"), app.user("b"));
    app.answer(app.game(&Game::upcoming()), &b, "tie");
    assert_eq!(merge(&app, &admin, &a, &b).await.json["username"], "b");
}
