//! Importing past editions, from the dumps in `tests/history`.

mod common;

use std::fs;
use std::path::Path;

use axum::http::StatusCode;
use common::TestApp;
use typerek::import;
use typerek::store::{Db, participations, pools, users};

const HISTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history");

fn manifest() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history/history.json"))
}

/// The error of importing the history with one of its files changed.
fn import_with(file: &str, change: impl Fn(&str) -> String) -> String {
    let directory = std::env::temp_dir().join(format!("typerek-{}-{file}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    for entry in fs::read_dir(HISTORY).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let text = if name == file { change(&text) } else { text };
        fs::write(directory.join(name), text).unwrap();
    }
    let db = Db::open_in_memory().unwrap();
    let error = import::run(&mut db.lock(), &directory.join("history.json")).unwrap_err();
    assert!(users::all(&db.lock()).unwrap().is_empty(), "a failed import must leave no trace");
    fs::remove_dir_all(directory).unwrap();
    format!("{error:#}")
}

#[test]
fn imports_every_edition() {
    let db = Db::open_in_memory().unwrap();
    let summary = import::run(&mut db.lock(), manifest()).unwrap();
    assert_eq!(
        summary,
        [
            "Euro 2024: 2 players, 2 matches, 3 bets, won by bob",
            "Euro 2024 (side): 1 players, 2 matches, 1 bets, won by amy_b",
            "World Cup 2026: 1 players, 1 matches, 1 bets, won by amy_b",
            "2 accounts without a password: bob, cat",
        ]
    );
    let conn = db.lock();

    // Accounts keep their ids, passwords and settings; only references to people who
    // are gone and the push subscriptions are dropped.
    let amy = users::find(&conn, 10).unwrap().unwrap();
    assert_eq!((amy.username.as_str(), amy.password_digest.as_deref()), ("amy_b", Some("digest")));
    assert!(amy.admin && amy.active && amy.settings.bet_lock && !amy.settings.push_enabled);
    assert_eq!((amy.invited_by_id, amy.settings.favorite_user_ids), (None, vec![12]));
    // Someone from an old edition only can be invited again.
    let bob = users::find_by_username(&conn, "bob").unwrap().unwrap();
    assert!(!bob.active && bob.password_digest.is_none());
    assert_eq!(users::all(&conn).unwrap().len(), 3);

    let old = pools::find(&conn, 1).unwrap().unwrap();
    let players = participations::of_pool(&conn, old.id).unwrap();
    let players: Vec<_> = players.iter().map(|p| (p.username.as_str(), p.user_id, p.fin)).collect();
    assert_eq!(players, [("amy", 10, true), ("bob", bob.id, false)]);

    // The leagues share the matches, and a bet on a mirrored match is turned around.
    let count = |sql| conn.query_row::<i64, _, _>(sql, [], |row| row.get(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM matches"), 3);
    assert_eq!(count("SELECT count(*) FROM answers WHERE result = 'win_tie_a'"), 1);
    assert_eq!(count("SELECT count(*) FROM answers WHERE locked"), 1);
}

#[tokio::test]
async fn imported_players_see_the_leagues_they_played_in() {
    let app = TestApp::new();
    let (amy, bob, cat) = {
        let mut conn = app.state.db.lock();
        conn.execute_batch("DELETE FROM pools; DELETE FROM tournaments;").unwrap();
        import::run(&mut conn, manifest()).unwrap();
        // The dump has a made-up digest, which cannot sign anyone in.
        let user = |name| users::find_by_username(&conn, name).unwrap().unwrap();
        (user("amy_b"), user("bob"), user("cat"))
    };
    let bob = {
        let digest = bcrypt::hash(common::PASSWORD, 4).unwrap();
        users::activate(&app.state.db.lock(), bob.id, &digest).unwrap()
    };
    let leagues = async |user| {
        let pools = app.get("/api/v1/pools", user).await.json;
        let title = |pool: &serde_json::Value| format!("{} {}", pool["tournament"], pool["name"]);
        pools.as_array().unwrap().iter().map(title).collect::<Vec<_>>()
    };
    // Bob needs no invitation to the past, but does not see the other leagues.
    assert_eq!(leagues(&bob).await, ["\"Euro 2024\" null"]);
    assert_eq!(leagues(&amy).await.len(), 3);
    assert!(leagues(&cat).await.is_empty());

    let own = pools::visible_to(&app.state.db.lock(), &bob).unwrap().swap_remove(0);
    let ranking = app.get(format!("/api/v1/ranking?pool={}", own.id), &bob).await;
    assert_eq!(ranking.json["entries"][0]["user"]["username"], "bob");
    let foreign = app.get(format!("/api/v1/ranking?pool={}", own.id + 1), &bob).await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);
}

#[test]
fn refuses_inconsistent_history() {
    let unknown = import_with("players.csv", |text| text.replace("bob,bob,old", "bob,bob,new"));
    assert!(unknown.contains("bob of edition old is not on the players list"), "{unknown}");
    let twice = import_with("players.csv", |text| text.replace("bob,bob", "Amy,bob"));
    assert!(twice.contains("already takes part"), "{twice}");
    let case = import_with("players.csv", |text| text.replace("Amy,amy_b", "amy ,amy_b"));
    assert!(case.contains("differ only in case"), "{case}");
    let password = import_with("new.sql", |text| text.replace("digest\t", "\\N\t"));
    assert!(password.contains("amy_b has no password"), "{password}");
    let odds = import_with("side.sql", |text| text.replace("2.1\t1.1", "2.1\t1.3"));
    assert!(odds.contains("Szkocja – Niemcy"), "{odds}");
    let start = import_with("side.sql", |text| text.replace("06-20 19:00", "06-20 20:00"));
    assert!(start.contains("differs from the other pool"), "{start}");
    let column = import_with("old.sql", |text| text.replace("result_a", "score_a"));
    assert!(column.contains("no column result_a"), "{column}");
    let odds = import_with("new.sql", |text| text.replace("win_a", "odds_a"));
    assert!(odds.contains("no column win_a"), "{odds}");
    let half = import_with("old.sql", |text| text.replace("\t5\t1\n", "\t5\t\\N\n"));
    assert!(half.contains("only one team has a result"), "{half}");
    let flag = import_with("new.sql", |text| text.replace("\tt\t", "\tyes\t"));
    assert!(flag.contains("\"yes\""), "{flag}");
    let binary = import_with("old.sql", |text| format!("PGDMP{text}"));
    assert!(binary.contains("binary dump"), "{binary}");
}

#[test]
fn refuses_to_import_into_a_database_in_use() {
    let app = TestApp::new();
    assert!(import::run(&mut app.state.db.lock(), manifest()).is_err());
}
