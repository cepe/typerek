//! Tournaments side by side, and careers across them.

mod common;

use axum::http::{Method, StatusCode};
use common::{Game, TestApp};
use serde_json::json;

#[tokio::test]
async fn every_pool_has_its_own_matches_bets_and_ranking() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    let old = app.game(&Game::finished((1, 0)));
    app.answer(old, &amy, "win_a");
    let next = app.pool("World Cup 2030", None);
    let upcoming = app.game(&Game::upcoming());

    // Bob does not know about the new one until he is added to it.
    let bet = format!("/api/v1/matches/{upcoming}/bet?pool={}", next.id);
    let place_bet = || app.send(Method::PUT, &bet, &bob, json!({ "result": "tie" }));
    assert_eq!(app.get("/api/v1/matches", &bob).await.json["finished"][0]["id"], old);
    assert_eq!(place_bet().await.status, StatusCode::NOT_FOUND);
    // Bets are for participants, also for those who can see the league anyway.
    typerek::store::roles::set_inviter(&app.state.db.lock(), next.id, bob.id, true).unwrap();

    // Without a pool requests are about the newest one.
    let list = app.get("/api/v1/matches", &bob).await.json;
    assert_eq!((&list["not_finished"][0]["id"], &list["finished"]), (&json!(upcoming), &json!([])));
    assert_eq!(app.get("/api/v1/ranking", &bob).await.json["entries"], json!([]));

    let list = app.get("/api/v1/matches?pool=1", &bob).await.json;
    assert_eq!((&list["finished"][0]["id"], &list["not_finished"]), (&json!(old), &json!([])));
    let ranking = app.get("/api/v1/ranking?pool=1", &bob).await.json;
    assert_eq!(ranking["entries"][0]["user"]["username"], "amy");
    let profile = app.get(format!("/api/v1/users/{}?pool=1", amy.id), &bob).await.json;
    assert_eq!(profile["started_matches"][0]["answer"], "win_a");

    // A match only exists within its own tournament.
    assert_eq!(app.get(format!("/api/v1/matches/{old}"), &bob).await.status, StatusCode::NOT_FOUND);
    for pool in ["999", "x"] {
        let path = format!("/api/v1/ranking?pool={pool}");
        assert_eq!(app.get(path, &bob).await.status, StatusCode::NOT_FOUND);
    }

    // Nor can it be changed or bet on from another one.
    let admin = app.admin();
    for (method, action, body) in [
        (Method::PUT, "", json!({ "team_a": "X" })),
        (Method::DELETE, "", json!(null)),
        (Method::PUT, "/bet", json!({ "result": "tie" })),
        (Method::PUT, "/lock", json!({ "locked": true })),
    ] {
        let path = format!("/api/v1/matches/{upcoming}{action}?pool=1");
        assert_eq!(app.send(method, path, &admin, body).await.status, StatusCode::NOT_FOUND);
    }
    app.state.db.lock().execute("DELETE FROM users WHERE id = ?", [admin.id]).unwrap();

    assert_eq!(place_bet().await.status, StatusCode::UNPROCESSABLE_ENTITY);
    app.join(&next, &bob);
    assert_eq!(place_bet().await.status, StatusCode::OK);
    let ranking = app.get("/api/v1/ranking", &bob).await.json;
    assert_eq!(ranking["entries"].as_array().unwrap().len(), 1);
    assert_eq!(ranking["entries"][0]["user"]["id"], bob.id);
}

#[tokio::test]
async fn pools_of_one_tournament_share_matches_but_not_bets() {
    let app = TestApp::new();
    let amy = app.user("amy");
    let game = app.game(&Game::finished((1, 0)));
    app.answer(game, &amy, "win_a");
    let second = app.pool("Euro 2028", Some("friends"));
    app.join(&second, &amy);
    app.answer(game, &amy, "tie");

    for (pool, bet, points) in [(1, "win_a", 1.5), (second.id, "tie", 0.0)] {
        let game = app.get(format!("/api/v1/matches/{game}?pool={pool}"), &amy).await.json;
        assert_eq!(game["my_answer"], bet);
        assert_eq!(game["participants"].as_array().unwrap().len(), 1);
        let ranking = app.get(format!("/api/v1/ranking?pool={pool}"), &amy).await.json;
        assert_eq!(ranking["entries"][0]["points"], points);
    }
}

#[tokio::test]
async fn admins_add_and_edit_pools() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let post = |user, body| app.send(Method::POST, "/api/v1/pools", user, body);
    let next = json!({ "tournament": " World Cup 2030 ", "rewarded_positions": 4 });
    assert_eq!(post(&amy, next.clone()).await.status, StatusCode::FORBIDDEN);

    let created = post(&admin, next.clone()).await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(
        created.json,
        json!({
            "id": 2, "tournament": "World Cup 2030", "name": null, "rewarded_positions": 4,
            "players": 0, "matches": 0, "finished_matches": 0, "joined": false, "open": true, "has_bets": false,
            "can_invite": true, "can_manage_matches": true, "podium": [],
        })
    );
    for taken in [next, json!({ "tournament": "" })] {
        let refused = post(&admin, taken).await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(refused.json["error"]["fields"]["tournament"].is_array());
    }

    let put = |body| app.send(Method::PUT, "/api/v1/pools/2", &admin, body);
    let renamed = put(json!({ "tournament": "Mundial 2030", "name": "", "rewarded_positions": 3 }));
    assert_eq!(renamed.await.json["tournament"], "Mundial 2030");
    let conflict = put(json!({ "tournament": "Euro 2028", "rewarded_positions": 3 })).await;
    assert_eq!(conflict.status, StatusCode::UNPROCESSABLE_ENTITY);

    // A league cannot take the name of another one of the same tournament.
    let league = app.pool("Mundial 2030", Some("friends"));
    let clash = json!({ "tournament": "MŚ 2030", "name": null, "rewarded_positions": 3 });
    let clash = app.send(Method::PUT, format!("/api/v1/pools/{}", league.id), &admin, clash).await;
    assert_eq!(clash.status, StatusCode::UNPROCESSABLE_ENTITY);
    app.state.db.lock().execute("DELETE FROM pools WHERE id = ?", [league.id]).unwrap();

    let pools = app.get("/api/v1/pools", &admin).await.json;
    let names: Vec<_> = pools.as_array().unwrap().iter().map(|p| &p["tournament"]).collect();
    assert_eq!(names, ["Mundial 2030", "Euro 2028"]);
}

#[tokio::test]
async fn lists_a_players_career() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    let game = app.game(&Game::finished((1, 0)));
    app.answer(game, &amy, "win_a");

    let second = app.pool("World Cup 2030", None);
    app.join(&second, &amy);
    app.join(&second, &bob);
    let game = app.game(&Game::finished((0, 1)));
    app.answer(game, &amy, "not_tie");
    app.answer(game, &bob, "win_b");

    // Amy does not take part in this one.
    let third = app.pool("Euro 2032", None);
    app.join(&third, &bob);
    app.game(&Game::finished((0, 1)));
    app.game(&Game::upcoming());

    let career = app.get(format!("/api/v1/users/{}/career", amy.id), &bob).await.json;
    assert_eq!(career["user"]["username"], "amy");
    let seasons: Vec<_> = career["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["pool"]["tournament"].as_str().unwrap(), s["position"].as_u64().unwrap()))
        .collect();
    assert_eq!(seasons, [("World Cup 2030", 2), ("Euro 2028", 1)]);
    let missing = app.get("/api/v1/users/999/career", &amy).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    // Of bob's career, amy sees only the tournaments that she played in too.
    let career = app.get(format!("/api/v1/users/{}/career", bob.id), &amy).await.json;
    assert_eq!(career["seasons"].as_array().unwrap().len(), 2);

    let pools = app.get("/api/v1/pools", &amy).await.json;
    assert_eq!(pools.as_array().unwrap().len(), 2);
    assert_eq!(pools[0]["podium"][0]["user"]["username"], "bob");
    let pools = app.get("/api/v1/pools", &bob).await.json;
    assert_eq!((&pools[0]["matches"], &pools[0]["finished_matches"]), (&json!(2), &json!(1)));
}

#[tokio::test]
async fn rankings_follow_every_change_they_depend_on() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let game = app.game(&Game::started());
    app.answer(game, &amy, "win_a");
    let top = async || {
        let ranking = app.get("/api/v1/ranking", &amy).await.json;
        let history = app.get("/api/v1/ranking/history", &amy).await.json;
        let top = &ranking["entries"][0];
        let name = top["user"]["username"].as_str().unwrap().to_owned();
        let players = ranking["entries"].as_array().unwrap().len();
        assert_eq!(history["series"].as_array().unwrap().len(), players);
        (name, top["points"].as_f64().unwrap(), players)
    };
    assert_eq!(top().await, ("admin".into(), 0.0, 2));

    // Results and odds, corrected and withdrawn.
    let path = format!("/api/v1/matches/{game}");
    for (change, expected) in [
        (json!({ "result_a": 1, "result_b": 0 }), ("amy", 1.5)),
        (json!({ "win_a": 1.8 }), ("amy", 1.8)),
        (json!({ "result_a": 0, "result_b": 0 }), ("admin", 0.0)),
        (json!({ "result_a": 2, "result_b": 0 }), ("amy", 1.8)),
        (json!({ "result_a": null, "result_b": null }), ("admin", 0.0)),
    ] {
        app.send(Method::PUT, &path, &admin, change).await;
        assert_eq!(top().await, (expected.0.into(), expected.1, 2));
    }

    // Participants who join, and who are deleted along with their account.
    let bob = app.user("bob");
    assert_eq!(top().await.2, 3);
    app.send(Method::DELETE, format!("/api/v1/users/{}", bob.id), &admin, json!(null)).await;
    assert_eq!(top().await.2, 2);
}

#[tokio::test]
async fn only_a_league_without_bets_can_be_deleted() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let delete =
        |id: i64, by| app.send(Method::DELETE, format!("/api/v1/pools/{id}"), by, json!(null));
    app.answer(app.game(&Game::upcoming()), &amy, "tie");
    let friends = app.pool("Euro 2028", Some("friends"));
    app.join(&friends, &amy);
    let test = app.pool("Test", None);
    app.join(&test, &amy);
    app.game(&Game::upcoming());

    assert_eq!(delete(test.id, &amy).await.status, StatusCode::FORBIDDEN);
    assert_eq!(delete(999, &admin).await.status, StatusCode::NOT_FOUND);
    let refused = delete(1, &admin).await;
    assert_eq!(
        refused.json["error"]["message"],
        "Nie można usunąć turnieju, w którym ktoś już typował."
    );
    // The matches stay for as long as another league has them.
    for (id, tournaments, matches) in [(friends.id, 2, 2), (test.id, 1, 1)] {
        assert_eq!(delete(id, &admin).await.status, StatusCode::NO_CONTENT);
        assert_eq!(app.query("SELECT count(*) FROM tournaments"), tournaments);
        assert_eq!(app.query("SELECT count(*) FROM matches"), matches);
    }
    assert_eq!(app.query("SELECT count(*) FROM participations WHERE pool_id <> 1"), 0);
    assert_eq!(app.query("SELECT count(*) FROM answers"), 1);
    assert_eq!(app.get("/api/v1/pools", &admin).await.json[0]["has_bets"], true);
}
