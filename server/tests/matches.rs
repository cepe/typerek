//! Matches, bets and the ranking, including who may see whose bets and when.

mod common;

use axum::http::{Method, StatusCode};
use common::{Game, TestApp};
use serde_json::{Value, json};

fn participants(game: &Value) -> Vec<(&str, Option<&str>)> {
    game["participants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["user"]["username"].as_str().unwrap(), p["result"].as_str()))
        .collect()
}

#[tokio::test]
async fn bets_stay_secret_until_the_match_starts() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    let (upcoming, started) = (app.game(&Game::upcoming()), app.game(&Game::started()));
    for game in [upcoming, started] {
        app.answer(game, &amy, "win_a");
        app.answer(game, &bob, "tie");
    }

    let game = app.get(&format!("/api/v1/matches/{upcoming}"), &amy).await.json;
    assert_eq!(game["my_answer"], "win_a");
    assert!(game.get("participants").is_none());

    let game = app.get(&format!("/api/v1/matches/{started}"), &amy).await.json;
    assert_eq!(participants(&game), [("amy", Some("win_a")), ("bob", Some("tie"))]);

    let bets = app.get("/api/v1/bets", &amy).await.json;
    assert_eq!(bets.as_array().unwrap().len(), 1);
    assert_eq!(bets[0]["id"], started);

    let profile = app.get(&format!("/api/v1/users/{}", bob.id), &amy).await.json;
    let matches = profile["started_matches"].as_array().unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!((&matches[0]["id"], &matches[0]["answer"]), (&json!(started), &json!("tie")));
}

#[tokio::test]
async fn lists_upcoming_matches_soonest_first_and_results_latest_first() {
    let app = TestApp::new();
    let amy = app.user("amy");
    let upcoming = app.game(&Game::upcoming());
    let started = app.game(&Game::started());
    let finished = app.game(&Game::finished((2, 1)));
    let list = app.get("/api/v1/matches", &amy).await.json;
    assert_eq!(list["not_finished"][0]["id"], started);
    assert_eq!(list["not_finished"][1]["id"], upcoming);
    assert_eq!(list["finished"][0]["id"], finished);
    assert_eq!(list["finished"][0]["odds"]["win_tie_b"], 2.1);
}

#[tokio::test]
async fn bets_can_be_changed_until_the_match_starts() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    let upcoming = format!("/api/v1/matches/{}/bet", app.game(&Game::upcoming()));
    for result in ["tie", "win_tie_a"] {
        // The user_id is not the caller's to choose.
        let body = json!({ "result": result, "user_id": bob.id });
        let bet = app.send(Method::PUT, &upcoming, &amy, body).await;
        assert_eq!(bet.status, StatusCode::OK);
        assert_eq!((&bet.json["result"], &bet.json["locked"]), (&json!(result), &json!(false)));
    }
    assert_eq!(app.query("SELECT count(*) FROM answers"), 1);
    assert_eq!(app.query("SELECT user_id FROM answers JOIN participations ON participations.id = participation_id"), amy.id);

    let known = Game { score: Some((1, 0)), ..Game::upcoming() };
    for closed in [Game::started(), Game::finished((1, 0)), known] {
        let path = format!("/api/v1/matches/{}/bet", app.game(&closed));
        let bet = app.send(Method::PUT, &path, &amy, json!({ "result": "tie" })).await;
        assert_eq!(bet.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(bet.json["error"]["message"], "Mecz już się rozpoczął.");
    }
    let unknown = app.send(Method::PUT, &upcoming, &amy, json!({ "result": "bogus" })).await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);
    let missing =
        app.send(Method::PUT, "/api/v1/matches/999/bet", &amy, json!({ "result": "tie" })).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(app.query("SELECT count(*) FROM answers"), 1);
}

#[tokio::test]
async fn a_locked_bet_cannot_be_changed_while_the_lock_setting_is_on() {
    let app = TestApp::new();
    let amy = app.user("amy");
    let game = format!("/api/v1/matches/{}", app.game(&Game::upcoming()));
    let put = |action: &str, body| app.send(Method::PUT, format!("{game}/{action}"), &amy, body);

    let too_early = put("lock", json!({ "locked": true })).await;
    assert_eq!(too_early.json["error"]["message"], "Najpierw zatypuj mecz.");
    put("bet", json!({ "result": "win_a" })).await;
    assert_eq!(put("lock", json!({ "locked": true })).await.json["locked"], true);

    app.configure(&amy, |settings| settings.bet_lock = true);
    let refused = put("bet", json!({ "result": "tie" })).await;
    assert_eq!(refused.json["error"]["message"], "Typ jest zablokowany.");

    app.configure(&amy, |settings| settings.bet_lock = false);
    let changed = put("bet", json!({ "result": "tie" })).await;
    assert_eq!((&changed.json["result"], &changed.json["locked"]), (&json!("tie"), &json!(true)));
}

#[tokio::test]
async fn admins_edit_matches() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let game = app.game(&Game::finished((1, 0)));
    app.answer(game, &amy, "win_a");
    let path = format!("/api/v1/matches/{game}");
    let put = |user, body| app.send(Method::PUT, &path, user, body);

    assert_eq!(put(&amy, json!({ "team_a": "X" })).await.status, StatusCode::FORBIDDEN);

    let start = "2026-06-11T19:00:00Z";
    let edited = put(&admin, json!({ "team_a": "Czechy", "win_a": 1.75, "start": start })).await;
    assert_eq!(edited.status, StatusCode::OK);
    assert_eq!(edited.json["team_a"], "Czechy");
    assert_eq!(edited.json["odds"]["win_a"], 1.75);
    assert_eq!(edited.json["start"], start);
    // Omitted fields keep their values, null clears them.
    assert_eq!(edited.json["result_a"], 1);
    let cleared = put(&admin, json!({ "result_a": null, "result_b": null, "win_a": null })).await;
    assert_eq!(cleared.json["finished"], false);
    assert_eq!(cleared.json["odds"]["win_a"], Value::Null);

    // With bets that are public already, betting cannot open again.
    let reopened = put(&admin, json!({ "start": "2099-06-11T19:00:00Z" })).await;
    assert_eq!(reopened.status, StatusCode::UNPROCESSABLE_ENTITY);

    let invalid =
        put(&admin, json!({ "team_a": "", "tie": -1, "result_a": 1.5, "result_b": 0 })).await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        invalid.json["error"]["message"],
        "Drużyna 1 nie może być puste, Kurs X musi być większe lub równe 0 \
         oraz Wynik drużyny 1 musi być liczbą całkowitą"
    );
    for (result, message) in [
        (json!({ "result_a": 1 }), "Wynik drużyny 2 nie może być puste"),
        (json!({ "result_a": -1, "result_b": 0 }), "Wynik drużyny 1 musi być większe lub równe 0"),
        (
            json!({ "result_a": 0, "result_b": 1e10 }),
            "Wynik drużyny 2 musi być mniejsze lub równe 99",
        ),
        (
            json!({ "result_b": null }),
            "Wynik drużyny 1 nie może być puste i Wynik drużyny 2 nie może być puste",
        ),
    ] {
        assert_eq!(put(&admin, result).await.json["error"]["message"], message);
    }
    assert_eq!(app.get(&path, &amy).await.json["team_a"], "Czechy");
}

#[tokio::test]
async fn admins_add_and_delete_matches() {
    let app = TestApp::new();
    let (admin, amy) = (app.admin(), app.user("amy"));
    let post = |user, body| app.send(Method::POST, "/api/v1/matches", user, body);
    let game = json!({ "team_a": "Polska", "team_b": "Czechy", "start": "2099-06-09T19:00:00Z",
                       "win_a": 2.5 });
    assert_eq!(post(&amy, game.clone()).await.status, StatusCode::FORBIDDEN);

    let created = post(&admin, game).await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(
        (&created.json["team_b"], &created.json["odds"]["win_a"]),
        (&json!("Czechy"), &json!(2.5))
    );
    assert_eq!(created.json["finished"], false);
    for (fields, invalid) in [
        (json!({ "team_a": "A", "team_b": "B" }), "start"),
        (json!({ "team_a": "A", "start": "2099-06-09T19:00:00Z" }), "team_b"),
    ] {
        let refused = post(&admin, fields).await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(refused.json["error"]["fields"][invalid].is_array());
    }

    let path = format!("/api/v1/matches/{}", created.json["id"]);
    app.send(Method::PUT, format!("{path}/bet"), &amy, json!({ "result": "tie" })).await;
    assert_eq!(
        app.send(Method::DELETE, &path, &amy, Value::Null).await.status,
        StatusCode::FORBIDDEN
    );
    let deleted = app.send(Method::DELETE, &path, &admin, Value::Null).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(app.query("SELECT count(*) FROM answers"), 0);

    // Once a match has started, only one without bets can go, such as one with a typo in
    // the date.
    let started = app.game(&Game::started());
    app.answer(started, &amy, "tie");
    for (game, status) in [
        (started, StatusCode::UNPROCESSABLE_ENTITY),
        (app.game(&Game::started()), StatusCode::NO_CONTENT),
    ] {
        let path = format!("/api/v1/matches/{game}");
        assert_eq!(app.send(Method::DELETE, path, &admin, Value::Null).await.status, status);
    }
}

#[tokio::test]
async fn ranks_players_and_benchmarks() {
    let app = TestApp::new();
    let (amy, bob) = (app.user("amy"), app.user("Bob"));
    let game = app.game(&Game::finished((2, 0)));
    app.game(&Game::upcoming());
    app.answer(game, &bob, "win_a");
    app.answer(game, &amy, "tie");

    let ranking = app.get("/api/v1/ranking", &amy).await.json;
    assert_eq!(
        ranking["entries"][0],
        json!({
            "position": 1, "previous_position": null, "user": { "id": bob.id, "username": "Bob" },
            "points": 1.5, "accuracy": 1,
        })
    );
    assert_eq!(
        (&ranking["perfect_score"], &ranking["rewarded_positions"]),
        (&json!(1.5), &json!(5))
    );
    let benchmarks: Vec<_> = ranking["virtual_players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["key"].as_str().unwrap(), p["points"].as_f64().unwrap()))
        .collect();
    assert_eq!(
        benchmarks,
        [("favourite", 1.5), ("second_odds", 0.0), ("draw", 0.0), ("underdog", 0.0)]
    );

    let history = app.get("/api/v1/ranking/history", &amy).await.json;
    assert_eq!(history["matches"].as_array().unwrap().len(), 1);
    assert_eq!(history["series"][1]["points"], json!([1.5]));

    let profile = app.get("/api/v1/ranking/virtual_players/favourite", &amy).await.json;
    assert_eq!(profile["player"]["username"], "Faworyt");
    assert_eq!(profile["started_matches"][0]["answer"], "win_a");
    let unknown = app.get("/api/v1/ranking/virtual_players/nope", &amy).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}
