//! The score of a match in progress and what the ranking would be with it.

mod common;

use axum::http::{Method, StatusCode};
use common::{Game, TestApp};
use serde_json::{Value, json};

fn score(result_a: u32, result_b: u32) -> Value {
    json!({ "result_a": result_a, "result_b": result_b })
}

#[tokio::test]
async fn a_live_score_changes_only_the_preview_of_the_ranking() {
    let app = TestApp::new();
    let admin = app.admin();
    let (amy, bob) = (app.user("amy"), app.user("bob"));
    let (first, second) = (app.game(&Game::started()), app.game(&Game::started()));
    app.answer(first, &amy, "win_a");
    app.answer(second, &bob, "tie");
    let path = format!("/api/v1/matches/{first}/live");

    let set = app.send(Method::PUT, &path, &admin, score(1, 0)).await;
    assert_eq!(set.status, StatusCode::NO_CONTENT);

    let live = app.get("/api/v1/ranking/live", &amy).await.json;
    assert_eq!(live["matches"][0]["live"]["result_a"], 1);
    assert_eq!(live["matches"][0]["live"]["updated_by"], "admin");
    assert_eq!(live["matches"][1]["live"], Value::Null);
    let best = &live["entries"][0];
    assert_eq!((&best["user"]["username"], &best["points"]), (&json!("amy"), &json!(1.5)));
    assert_eq!((&best["current_points"], &best["bets"][0]["points"]), (&json!(0.0), &json!(1.5)));

    // Nothing official has changed.
    let ranking = app.get("/api/v1/ranking", &amy).await.json;
    assert_eq!(ranking["entries"][0]["points"], 0.0);
    let game = app.get(&format!("/api/v1/matches/{first}"), &amy).await.json;
    assert_eq!((&game["finished"], &game["live"]["result_a"]), (&json!(false), &json!(1)));
    assert_eq!(app.query("SELECT count(*) FROM push_outbox"), 0);

    // The final result replaces the live score.
    let finish = format!("/api/v1/matches/{first}");
    assert_eq!(app.send(Method::PUT, &finish, &admin, score(0, 0)).await.status, StatusCode::OK);
    assert_eq!(app.query("SELECT count(*) FROM live_scores"), 0);
    let late = app.send(Method::PUT, &path, &admin, score(2, 0)).await;
    assert_eq!(late.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn only_scorekeepers_report_matches_in_progress() {
    let app = TestApp::new();
    let admin = app.admin();
    let amy = app.user("amy");
    let started = format!("/api/v1/matches/{}/live", app.game(&Game::started()));
    let upcoming = format!("/api/v1/matches/{}/live", app.game(&Game::upcoming()));

    assert_eq!(
        app.send(Method::PUT, &started, &amy, score(1, 0)).await.status,
        StatusCode::FORBIDDEN
    );
    let early = app.send(Method::PUT, &upcoming, &admin, score(1, 0)).await;
    assert_eq!(early.status, StatusCode::UNPROCESSABLE_ENTITY);

    app.send(Method::PUT, &started, &admin, score(1, 0)).await;
    let removed = app.send(Method::DELETE, &started, &admin, json!({})).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(app.query("SELECT count(*) FROM live_scores"), 0);
}
