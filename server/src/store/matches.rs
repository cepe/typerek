use rusqlite::{Connection, OptionalExtension, Result, Row, named_params};

use super::Timestamp;
use crate::domain::{Match, Odds};

fn from_row(row: &Row<'_>) -> Result<Match> {
    Ok(Match {
        id: row.get("id")?,
        team_a: row.get("team_a")?,
        team_b: row.get("team_b")?,
        start: row.get::<_, Timestamp>("start")?.0,
        odds: Odds {
            win_a: row.get("win_a")?,
            tie: row.get("tie")?,
            win_b: row.get("win_b")?,
            win_tie_a: row.get("win_tie_a")?,
            win_tie_b: row.get("win_tie_b")?,
            not_tie: row.get("not_tie")?,
        },
        result_a: row.get("result_a")?,
        result_b: row.get("result_b")?,
    })
}

pub fn find(conn: &Connection, id: i64) -> Result<Option<Match>> {
    conn.prepare_cached("SELECT * FROM matches WHERE id = ?")?.query_row([id], from_row).optional()
}

/// Every match in chronological order.
pub fn all(conn: &Connection) -> Result<Vec<Match>> {
    conn.prepare_cached("SELECT * FROM matches ORDER BY start, id")?
        .query_map([], from_row)?
        .collect()
}

/// The finished matches in chronological order.
pub fn finished(conn: &Connection) -> Result<Vec<Match>> {
    let mut matches = all(conn)?;
    matches.retain(Match::finished);
    Ok(matches)
}

pub fn update(conn: &Connection, game: &Match) -> Result<()> {
    conn.prepare_cached(
        "UPDATE matches
         SET team_a = :team_a, team_b = :team_b, start = :start,
             win_a = :win_a, tie = :tie, win_b = :win_b,
             win_tie_a = :win_tie_a, win_tie_b = :win_tie_b, not_tie = :not_tie,
             result_a = :result_a, result_b = :result_b, updated_at = :now
         WHERE id = :id",
    )?
    .execute(named_params! {
        ":id": game.id,
        ":team_a": game.team_a,
        ":team_b": game.team_b,
        ":start": Timestamp(game.start),
        ":win_a": game.odds.win_a,
        ":tie": game.odds.tie,
        ":win_b": game.odds.win_b,
        ":win_tie_a": game.odds.win_tie_a,
        ":win_tie_b": game.odds.win_tie_b,
        ":not_tie": game.odds.not_tie,
        ":result_a": game.result_a,
        ":result_b": game.result_b,
        ":now": Timestamp::now(),
    })?;
    Ok(())
}
