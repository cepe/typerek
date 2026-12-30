//! Matches and the bets on them.

mod patch;
mod views;

use std::collections::HashMap;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing;
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use self::patch::MatchPatch;
use self::views::{MatchDetail, MatchView, alphabetical_standings};
use super::extract::{Admin, CurrentUser, Id, InPool, Json};
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::{Answer, Bet, Match, Pool, User};
use crate::services::{betting, schedule};
use crate::store::{answers, matches};

pub use self::views::ProfileMatch;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/matches", routing::get(list).post(create))
        .route("/matches/{id}", routing::get(get).put(update).patch(update).delete(delete))
        .route("/matches/{id}/bet", routing::put(place_bet))
        .route("/matches/{id}/lock", routing::put(set_lock))
        .route("/bets", routing::get(list_bets))
}

#[derive(Serialize)]
pub struct MatchList {
    not_finished: Vec<MatchView>,
    finished: Vec<MatchView>,
}

async fn list(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    InPool(pool): InPool,
) -> ApiResult<Json<MatchList>> {
    let conn = app.db.lock();
    let now = Utc::now();
    let mine: HashMap<i64, Answer> =
        answers::of_user(&conn, pool.id, user.id)?.into_iter().map(|a| (a.match_id, a)).collect();
    let view = |game: Match| {
        let answer = mine.get(&game.id);
        MatchView::new(game, answer, now)
    };
    let (finished, not_finished): (Vec<_>, Vec<_>) =
        matches::of_tournament(&conn, pool.tournament_id)?.into_iter().partition(Match::finished);
    Ok(Json(MatchList {
        // Upcoming matches soonest first, results latest first.
        not_finished: not_finished.into_iter().map(view).collect(),
        finished: finished.into_iter().rev().map(view).collect(),
    }))
}

async fn get(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    InPool(pool): InPool,
    Id(id): Id,
) -> ApiResult<Json<MatchDetail>> {
    let conn = app.db.lock();
    let game = matches::find(&conn, pool.tournament_id, id)?.ok_or(ApiError::NotFound)?;
    Ok(Json(detail(&app, &conn, &pool, game, &user)?))
}

fn detail(
    app: &App,
    conn: &Connection,
    pool: &Pool,
    game: Match,
    viewer: &User,
) -> rusqlite::Result<MatchDetail> {
    let answers = answers::of_match(conn, pool.id, game.id)?;
    let standings = alphabetical_standings(app, conn, pool)?;
    Ok(MatchDetail::new(game, viewer, &answers, &standings, Utc::now()))
}

async fn create(
    State(app): State<AppState>,
    Admin(user): Admin,
    InPool(pool): InPool,
    Json(patch): Json<MatchPatch>,
) -> ApiResult<(StatusCode, Json<MatchDetail>)> {
    let mut game = patch.into_match()?;
    let conn = app.db.lock();
    game.id = matches::create(&conn, pool.tournament_id, &game)?;
    Ok((StatusCode::CREATED, Json(detail(&app, &conn, &pool, game, &user)?)))
}

async fn update(
    State(app): State<AppState>,
    Admin(user): Admin,
    InPool(pool): InPool,
    Id(id): Id,
    Json(patch): Json<MatchPatch>,
) -> ApiResult<Json<MatchDetail>> {
    patch.validate()?;
    let mut conn = app.db.lock();
    let game = schedule::edit_match(&mut conn, &pool, id, Utc::now(), |game| patch.apply_to(game))?;
    app.outbox_changed.notify_one();
    Ok(Json(detail(&app, &conn, &pool, game, &user)?))
}

async fn delete(
    State(app): State<AppState>,
    _: Admin,
    InPool(pool): InPool,
    Id(id): Id,
) -> ApiResult<StatusCode> {
    schedule::delete_match(&mut app.db.lock(), &pool, id, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct AnswerView {
    match_id: i64,
    result: Bet,
    locked: bool,
}

impl From<Answer> for AnswerView {
    fn from(answer: Answer) -> Self {
        Self { match_id: answer.match_id, result: answer.bet, locked: answer.locked }
    }
}

#[derive(Deserialize)]
pub struct BetRequest {
    result: Bet,
}

async fn place_bet(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    InPool(pool): InPool,
    Id(id): Id,
    Json(request): Json<BetRequest>,
) -> ApiResult<Json<AnswerView>> {
    let mut conn = app.db.lock();
    let answer = betting::place_bet(&mut conn, &pool, &user, id, request.result, Utc::now())?;
    Ok(Json(answer.into()))
}

#[derive(Deserialize)]
pub struct LockRequest {
    locked: bool,
}

async fn set_lock(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    InPool(pool): InPool,
    Id(id): Id,
    Json(request): Json<LockRequest>,
) -> ApiResult<Json<AnswerView>> {
    let answer =
        betting::set_lock(&mut app.db.lock(), &pool, &user, id, request.locked, Utc::now())?;
    Ok(Json(answer.into()))
}

/// Every started match with everyone's bets, oldest first.
async fn list_bets(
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
