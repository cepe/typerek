use rusqlite::{Connection, OptionalExtension, Result, Row, named_params};

use super::Timestamp;
use crate::domain::{Match, Odds, Score};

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
        score: Option::zip(row.get("result_a")?, row.get("result_b")?).map(|(a, b)| Score { a, b }),
    })
}

pub fn find(conn: &Connection, tournament_id: i64, id: i64) -> Result<Option<Match>> {
    conn.prepare_cached("SELECT * FROM matches WHERE tournament_id = ? AND id = ?")?
        .query_row([tournament_id, id], from_row)
        .optional()
}

/// The tournament's matches in chronological order.
pub fn of_tournament(conn: &Connection, tournament_id: i64) -> Result<Vec<Match>> {
    conn.prepare_cached("SELECT * FROM matches WHERE tournament_id = ? ORDER BY start, id")?
        .query_map([tournament_id], from_row)?
        .collect()
}

/// The tournament's finished matches in chronological order.
pub fn finished(conn: &Connection, tournament_id: i64) -> Result<Vec<Match>> {
    let mut matches = of_tournament(conn, tournament_id)?;
    matches.retain(Match::finished);
    Ok(matches)
}

/// Adds a match and returns its id; the one in `game` is ignored.
pub fn create(conn: &Connection, tournament_id: i64, game: &Match) -> Result<i64> {
    conn.prepare_cached(
        "INSERT INTO matches (tournament_id, team_a, team_b, start,
                              win_a, tie, win_b, win_tie_a, win_tie_b, not_tie,
                              result_a, result_b, created_at, updated_at)
         VALUES (:tournament_id, :team_a, :team_b, :start,
                 :win_a, :tie, :win_b, :win_tie_a, :win_tie_b, :not_tie,
                 :result_a, :result_b, :now, :now)
         RETURNING id",
    )?
    .query_row(
        named_params! {
            ":tournament_id": tournament_id,
            ":team_a": game.team_a,
            ":team_b": game.team_b,
            ":start": Timestamp(game.start),
            ":win_a": game.odds.win_a,
            ":tie": game.odds.tie,
            ":win_b": game.odds.win_b,
            ":win_tie_a": game.odds.win_tie_a,
            ":win_tie_b": game.odds.win_tie_b,
            ":not_tie": game.odds.not_tie,
            ":result_a": game.score.map(|score| score.a),
            ":result_b": game.score.map(|score| score.b),
            ":now": Timestamp::now(),
        },
        |row| row.get(0),
    )
}

/// Deletes the match together with the bets on it.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM matches WHERE id = ?")?.execute([id])?;
    Ok(())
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
        ":result_a": game.score.map(|score| score.a),
        ":result_b": game.score.map(|score| score.b),
        ":now": Timestamp::now(),
    })?;
    Ok(())
}
