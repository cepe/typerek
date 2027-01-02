//! Matches and the bets on them.

mod patch;
mod views;

use std::collections::HashMap;

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::routing;
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use self::patch::MatchPatch;
use self::views::{MatchDetail, MatchView, alphabetical_standings};
use super::extract::{CurrentUser, Id, InPool, Json, Scorekeeper};
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::domain::{Answer, Bet, Match, Pool, Score, User};
use crate::services::schedule::Imported;
use crate::services::{betting, schedule};
use crate::store::{answers, live_scores, matches};

pub use self::views::ProfileMatch;

/// Enough for the whole schedule of a tournament.
const MAX_SCHEDULE: usize = 128 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/matches", routing::get(list).post(create))
        .route(
            "/matches/batch",
            routing::post(import).put(update_many).layer(DefaultBodyLimit::max(MAX_SCHEDULE)),
        )
        .route("/matches/{id}", routing::get(get).put(update).patch(update).delete(delete))
        .route("/matches/{id}/bet", routing::put(place_bet))
        .route("/matches/{id}/live", routing::put(set_live).delete(clear_live))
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
    let mut live = live_scores::of_tournament(&conn, pool.tournament_id)?;
    let mut view = |game: Match| {
        let answer = mine.get(&game.id);
        let score = live.remove(&game.id);
        MatchView::new(game, answer, now).with_live(score)
    };
    let (finished, not_finished): (Vec<_>, Vec<_>) =
        matches::of_tournament(&conn, pool.tournament_id)?.into_iter().partition(Match::finished);
    Ok(Json(MatchList {
        // Upcoming matches soonest first, results latest first.
        not_finished: not_finished.into_iter().map(&mut view).collect(),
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
    let live = live_scores::find(conn, game.id)?;
    Ok(MatchDetail::new(game, viewer, &answers, &standings, Utc::now()).with_live(live))
}

async fn create(
    State(app): State<AppState>,
    Scorekeeper { user, pool }: Scorekeeper,
    Json(patch): Json<MatchPatch>,
) -> ApiResult<(StatusCode, Json<MatchDetail>)> {
    let game = patch.into_match()?;
    let conn = app.db.lock();
    let game = schedule::create_match(&conn, &pool, game)?;
    Ok((StatusCode::CREATED, Json(detail(&app, &conn, &pool, game, &user)?)))
}

#[derive(Deserialize)]
pub struct ImportRequest {
    matches: Vec<MatchPatch>,
    /// Only tell what would happen.
    #[serde(default)]
    dry_run: bool,
}

/// Adds a whole schedule. Tells about each match, in the same order, whether it was new.
async fn import(
    State(app): State<AppState>,
    Scorekeeper { pool, .. }: Scorekeeper,
    Json(request): Json<ImportRequest>,
) -> ApiResult<Json<Vec<Imported>>> {
    let games: Vec<Match> =
        request.matches.into_iter().map(MatchPatch::into_match).collect::<ApiResult<_>>()?;
    let mut conn = app.db.lock();
    Ok(Json(schedule::import_matches(&mut conn, &pool, &games, request.dry_run)?))
}

#[derive(Deserialize)]
pub struct BatchUpdate {
    matches: Vec<UpdateOfOne>,
}

#[derive(Deserialize)]
struct UpdateOfOne {
    id: i64,
    #[serde(flatten)]
    patch: MatchPatch,
}

async fn update_many(
    State(app): State<AppState>,
    Scorekeeper { pool, .. }: Scorekeeper,
    Json(request): Json<BatchUpdate>,
) -> ApiResult<StatusCode> {
    let changes = request
        .matches
        .into_iter()
        .map(|update| Ok((update.id, update.patch.into_changes()?)))
        .collect::<ApiResult<_>>()?;
    schedule::edit_matches(&mut app.db.lock(), &pool, Utc::now(), changes)?;
    app.outbox_changed.notify_one();
    Ok(StatusCode::NO_CONTENT)
}

async fn update(
    State(app): State<AppState>,
    Scorekeeper { user, pool }: Scorekeeper,
    Id(id): Id,
    Json(patch): Json<MatchPatch>,
) -> ApiResult<Json<MatchDetail>> {
    let changes = patch.into_changes()?;
    let mut conn = app.db.lock();
    let game = schedule::edit_match(&mut conn, &pool, id, Utc::now(), changes)?;
    app.outbox_changed.notify_one();
    Ok(Json(detail(&app, &conn, &pool, game, &user)?))
}

async fn delete(
    State(app): State<AppState>,
    Scorekeeper { pool, .. }: Scorekeeper,
    Id(id): Id,
) -> ApiResult<StatusCode> {
    schedule::delete_match(&mut app.db.lock(), &pool, id, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

/// Far more than a team has ever scored.
const MAX_GOALS: u32 = 99;

/// The whole score rather than a goal to add, so that two people reporting it at once do not
/// count one twice.
#[derive(Deserialize)]
pub struct LiveRequest {
    result_a: u32,
    result_b: u32,
}

async fn set_live(
    State(app): State<AppState>,
    Scorekeeper { user, pool }: Scorekeeper,
    Id(id): Id,
    Json(LiveRequest { result_a, result_b }): Json<LiveRequest>,
) -> ApiResult<StatusCode> {
    if result_a.max(result_b) > MAX_GOALS {
        return Err(ApiError::Unprocessable(format!("Wynik nie może przekraczać {MAX_GOALS}.")));
    }
    let score = Some(Score { a: result_a, b: result_b });
    schedule::set_live_score(&mut app.db.lock(), &pool, id, Utc::now(), user.id, score)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_live(
    State(app): State<AppState>,
    Scorekeeper { user, pool }: Scorekeeper,
    Id(id): Id,
) -> ApiResult<StatusCode> {
    schedule::set_live_score(&mut app.db.lock(), &pool, id, Utc::now(), user.id, None)?;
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
