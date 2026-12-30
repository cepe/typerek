use std::collections::HashMap;

use axum::extract::State;
use chrono::Utc;

use super::ApiResult;
use super::extract::{CurrentUser, InPool, Json};
use super::views::{MatchDetail, alphabetical_standings};
use crate::app::AppState;
use crate::domain::Answer;
use crate::store::{answers, matches};

/// Every started match with everyone's bets, oldest first.
pub async fn index(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    InPool(pool): InPool,
) -> ApiResult<Json<Vec<MatchDetail>>> {
    let conn = app.db.lock();
    let now = Utc::now();
    let standings = alphabetical_standings(&app, &conn, &pool)?;
    let mut by_match: HashMap<i64, Vec<Answer>> = HashMap::new();
    for answer in answers::of_pool(&conn, pool.id)? {
        by_match.entry(answer.match_id).or_default().push(answer);
    }
    let details = matches::of_tournament(&conn, pool.tournament_id)?
        .into_iter()
        .filter(|game| game.started(now))
        .map(|game| {
            let answers = by_match.remove(&game.id).unwrap_or_default();
            MatchDetail::new(game, &user, &answers, &standings, now)
        })
        .collect();
    Ok(Json(details))
}
