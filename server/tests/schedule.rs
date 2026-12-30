//! Adding and editing many matches at once.

mod common;

use axum::http::{Method, StatusCode};
use common::{Game, Response, TestApp};
use serde_json::{Value, json};
use typerek::domain::User;
use typerek::store::roles;

const PATH: &str = "/api/v1/matches/batch";

async fn import(app: &TestApp, user: &User, matches: &Value, dry_run: bool) -> Response {
    app.send(Method::POST, PATH, user, json!({ "matches": matches, "dry_run": dry_run })).await
}

fn game(start: &str, team_a: &str, team_b: &str) -> Value {
    json!({ "start": format!("2032-06-{start}:00Z"), "team_a": team_a, "team_b": team_b })
}

#[tokio::test]
async fn schedule_is_added_once_and_a_dry_run_adds_nothing() {
    let app = TestApp::new();
    let admin = app.admin();
    let schedule = json!([
        { "start": "2032-06-09T19:00:00Z", "team_a": "Polska", "team_b": "Niemcy", "win_a": 2.6 },
        game("20T19:00", "?", "?"),
        game("20T19:00", "?", "?"),
    ]);
    let all = |status: &str| json!([status, status, status]);
    assert_eq!(import(&app, &admin, &schedule, true).await.json, all("new"));
    assert_eq!(app.query("SELECT count(*) FROM matches"), 0);
    assert_eq!(import(&app, &admin, &schedule, false).await.json, all("new"));
    assert_eq!(import(&app, &admin, &schedule, false).await.json, all("existing"));
    assert_eq!(app.query("SELECT count(*) FROM matches"), 3);
    assert_eq!(app.query("SELECT count(*) FROM matches WHERE win_a = 2.6"), 1);

    // The teams of one of them are known by now, and the first match was moved.
    app.state
        .db
        .lock()
        .execute_batch(
            "UPDATE matches SET team_a = 'Włochy', team_b = 'Dania' WHERE id = 2;
             UPDATE matches SET start = '2032-06-10 19:00:00.000000' WHERE id = 1;",
        )
        .unwrap();
    let again = import(&app, &admin, &schedule, true).await.json;
    assert_eq!(again, json!(["other_time", "existing", "existing"]));
    let teams = json!([game("20T19:00", "Dania", "Włochy"), game("20T19:00", "Anglia", "Walia")]);
    assert_eq!(import(&app, &admin, &teams, true).await.json, json!(["existing", "slot_taken"]));
}

#[tokio::test]
async fn one_wrong_match_stops_the_whole_schedule() {
    let app = TestApp::new();
    let admin = app.admin();
    let schedule = json!([game("09T19:00", "Polska", "Niemcy"), game("10T19:00", "", "Dania")]);
    let response = import(&app, &admin, &schedule, false).await;
    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(app.query("SELECT count(*) FROM matches"), 0);
}

#[tokio::test]
async fn schedule_of_a_big_tournament_fits() {
    let app = TestApp::new();
    let admin = app.admin();
    let name = "Bośnia i Hercegowina";
    let schedule: Vec<Value> = (0..200)
        .map(|n| {
            json!({ "start": format!("2032-06-09T{:02}:{:02}:00Z", n / 60, n % 60),
                    "team_a": name, "team_b": format!("{name} {n}"), "win_a": 1.25, "tie": 1.25,
                    "win_b": 1.25, "win_tie_a": 1.25, "win_tie_b": 1.25, "not_tie": 1.25 })
        })
        .collect();
    assert_eq!(import(&app, &admin, &json!(schedule), false).await.status, StatusCode::OK);
    assert_eq!(app.query("SELECT count(*) FROM matches"), 200);
}

#[tokio::test]
async fn many_matches_are_edited_together_or_not_at_all() {
    let app = TestApp::new();
    let admin = app.admin();
    let (first, second) = (app.game(&Game::upcoming()), app.game(&Game::upcoming()));
    app.answer(first, &admin, "tie");
    let edit = async |matches: Value| {
        app.send(Method::PUT, PATH, &admin, json!({ "matches": matches })).await.status
    };

    let changes =
        json!([{ "id": first, "team_a": "Dania", "tie": null }, { "id": second, "win_a": 7 }]);
    assert_eq!(edit(changes).await, StatusCode::NO_CONTENT);
    // What was not sent stays, and so do the bets.
    let kept = "SELECT count(*) FROM matches WHERE team_a = 'Dania' AND team_b = 'Niemcy' AND tie IS NULL AND win_b = 4";
    assert_eq!(app.query(kept), 1);
    assert_eq!(app.query("SELECT count(*) FROM matches WHERE win_a = 7"), 1);
    assert_eq!(app.query("SELECT count(*) FROM answers"), 1);

    let started = app.game(&Game::started());
    for (other, status) in [
        (json!({ "id": started, "win_a": 9 }), StatusCode::UNPROCESSABLE_ENTITY),
        (json!({ "id": 99, "win_a": 9 }), StatusCode::NOT_FOUND),
        (json!({ "id": second, "win_a": -1 }), StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        assert_eq!(edit(json!([{ "id": first, "win_a": 9 }, other])).await, status);
    }
    assert_eq!(app.query("SELECT count(*) FROM matches WHERE win_a = 9"), 0);
}

#[tokio::test]
async fn only_those_who_manage_the_tournament_change_its_schedule() {
    let app = TestApp::new();
    let (admin, player) = (app.admin(), app.user("player"));
    let theirs = app.game(&Game::upcoming());
    let schedule = json!([game("09T19:00", "Polska", "Niemcy")]);
    let edit = json!({ "matches": [{ "id": theirs, "win_a": 9 }] });
    assert_eq!(import(&app, &player, &schedule, true).await.status, StatusCode::FORBIDDEN);
    let refused = app.send(Method::PUT, PATH, &player, edit.clone()).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    roles::set_scorekeeper(&app.state.db.lock(), 1, player.id, true).unwrap();
    assert_eq!(import(&app, &player, &schedule, false).await.status, StatusCode::OK);

    // A match of another tournament is not to be found.
    app.pool("Mundial 2030", None);
    let elsewhere = app.send(Method::PUT, format!("{PATH}?pool=2"), &admin, edit).await;
    assert_eq!(elsewhere.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn partly_known_matches_are_recognised_in_any_order() {
    let app = TestApp::new();
    let admin = app.admin();
    let at = "20T19:00";
    let there = json!([
        game(at, "Polska", "Niemcy"),
        game(at, "Dania", "Walia"),
        game("21T19:00", "Anglia", "?")
    ]);
    import(&app, &admin, &there, false).await;
    let again =
        json!([game(at, "?", "?"), game(at, "Polska", "?"), game("21T19:00", "?", "Anglia")]);
    let all = json!(["existing", "existing", "existing"]);
    assert_eq!(import(&app, &admin, &again, true).await.json, all);
    let filled = json!([game("21T19:00", "Włochy", "Anglia")]);
    assert_eq!(import(&app, &admin, &filled, true).await.json, json!(["slot_taken"]));
}
