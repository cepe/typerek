//! Tournaments side by side, careers and the all-time table.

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

    // The first bet makes bob a participant.
    let bet = format!("/api/v1/matches/{upcoming}/bet?pool={}", next.id);
    let bet = app.send(Method::PUT, bet, &bob, json!({ "result": "tie" })).await;
    assert_eq!(bet.status, StatusCode::OK);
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
            "players": 0, "matches": 0, "finished_matches": 0, "podium": [],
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

    let pools = app.get("/api/v1/pools", &amy).await.json;
    let names: Vec<_> = pools.as_array().unwrap().iter().map(|p| &p["tournament"]).collect();
    assert_eq!(names, ["Mundial 2030", "Euro 2028"]);
}

#[tokio::test]
async fn sums_up_careers_over_completed_pools() {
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

    // The last matches were yesterday; more of them may be on the way.
    assert_eq!(app.get("/api/v1/hall-of-fame", &amy).await.json, json!([]));
    let long_ago = "UPDATE matches SET start = '2020-01-01 00:00:00.000000'";
    app.state.db.lock().execute(long_ago, []).unwrap();

    // Still being played, so it does not count towards the all-time table.
    let third = app.pool("Euro 2032", None);
    app.join(&third, &bob);
    app.game(&Game::finished((0, 1)));
    app.game(&Game::upcoming());

    let table = app.get("/api/v1/hall-of-fame", &amy).await.json;
    assert_eq!(
        table,
        json!([
            { "user": { "id": bob.id, "username": "bob" }, "editions": 2, "wins": 1,
              "podiums": 2, "points": 4.0, "accuracy": 1 },
            { "user": { "id": amy.id, "username": "amy" }, "editions": 2, "wins": 1,
              "podiums": 2, "points": 2.7, "accuracy": 2 },
        ])
    );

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

    let pools = app.get("/api/v1/pools", &amy).await.json;
    assert_eq!(pools[1]["podium"][0]["user"]["username"], "bob");
    assert_eq!((&pools[0]["matches"], &pools[0]["finished_matches"]), (&json!(2), &json!(1)));
}
