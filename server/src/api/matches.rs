use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Deserializer, Serialize};

use super::extract::{Admin, CurrentUser, Id, InPool, Json};
use super::validation::{Field, ValidationErrors};
use super::views::{MatchDetail, MatchView, alphabetical_standings};
use super::{ApiError, ApiResult};
use crate::app::{App, AppState};
use crate::betting::{place_bet, set_lock};
use crate::domain::{Answer, Bet, Match, Odds, Pool, User};
use crate::push;
use crate::store::{answers, matches, reminders};

#[derive(Serialize)]
pub struct MatchList {
    not_finished: Vec<MatchView>,
    finished: Vec<MatchView>,
}

pub async fn index(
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

pub async fn show(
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

/// A change to a nullable field: left out of the request, or set (`null` clears it).
#[derive(Clone, Copy, Default)]
enum Change<T> {
    #[default]
    Keep,
    Set(Option<T>),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Change<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::deserialize(deserializer).map(Self::Set)
    }
}

/// The fields to change.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct MatchPatch {
    team_a: Option<String>,
    team_b: Option<String>,
    start: Option<DateTime<Utc>>,
    win_a: Change<f64>,
    tie: Change<f64>,
    win_b: Change<f64>,
    win_tie_a: Change<f64>,
    win_tie_b: Change<f64>,
    not_tie: Change<f64>,
    result_a: Change<f64>,
    result_b: Change<f64>,
}

impl MatchPatch {
    /// A new match made of these fields, of which the teams and the start are required.
    fn into_match(self) -> ApiResult<Match> {
        let missing = Field { key: "start", label: "Start" };
        let start = self.start.ok_or_else(|| ApiError::blank(missing))?;
        let blank = Match {
            id: 0,
            team_a: String::new(),
            team_b: String::new(),
            start,
            odds: Odds::default(),
            result_a: None,
            result_b: None,
        };
        let teams = (self.team_a.unwrap_or_default(), self.team_b.unwrap_or_default());
        Self { team_a: Some(teams.0), team_b: Some(teams.1), ..self }.apply_to(blank)
    }

    /// The match with the changes applied, if they are all valid.
    fn apply_to(self, mut game: Match) -> ApiResult<Match> {
        let mut errors = ValidationErrors::default();

        let teams = [
            ("team_a", "Drużyna 1", &mut game.team_a, self.team_a),
            ("team_b", "Drużyna 2", &mut game.team_b, self.team_b),
        ];
        for (key, label, team, change) in teams {
            if let Some(name) = change {
                errors.require_text(Field { key, label }, &name);
                *team = name;
            }
        }

        let odds = &mut game.odds;
        let odds = [
            ("win_a", "Kurs 1", &mut odds.win_a, self.win_a),
            ("tie", "Kurs X", &mut odds.tie, self.tie),
            ("win_b", "Kurs 2", &mut odds.win_b, self.win_b),
            ("win_tie_a", "Kurs 1X", &mut odds.win_tie_a, self.win_tie_a),
            ("win_tie_b", "Kurs X2", &mut odds.win_tie_b, self.win_tie_b),
            ("not_tie", "Kurs 12", &mut odds.not_tie, self.not_tie),
        ];
        for (key, label, current, change) in odds {
            if let Change::Set(value) = change {
                if let Some(number) = value {
                    errors.require_non_negative(Field { key, label }, number);
                }
                *current = value;
            }
        }

        let results = [
            ("result_a", "Wynik drużyny 1", &mut game.result_a, self.result_a),
            ("result_b", "Wynik drużyny 2", &mut game.result_b, self.result_b),
        ];
        for (key, label, current, change) in results {
            if let Change::Set(value) = change {
                if let Some(number) = value {
                    let field = Field { key, label };
                    if number.fract() == 0.0 {
                        errors.require_non_negative(field, number);
                    } else {
                        errors.add(field, "musi być liczbą całkowitą");
                    }
                }
                *current = value.map(|number| number as i64);
            }
        }

        if let Some(start) = self.start {
            game.start = start;
        }
        errors.into_result().map(|()| game)
    }
}

pub async fn create(
    State(app): State<AppState>,
    Admin(user): Admin,
    InPool(pool): InPool,
    Json(fields): Json<MatchPatch>,
) -> ApiResult<(StatusCode, Json<MatchDetail>)> {
    let mut game = fields.into_match()?;
    let conn = app.db.lock();
    game.id = matches::create(&conn, pool.tournament_id, &game)?;
    Ok((StatusCode::CREATED, Json(detail(&app, &conn, &pool, game, &user)?)))
}

pub async fn update(
    State(app): State<AppState>,
    Admin(user): Admin,
    InPool(pool): InPool,
    Id(id): Id,
    Json(patch): Json<MatchPatch>,
) -> ApiResult<Json<MatchDetail>> {
    let now = Utc::now();
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    let before = matches::find(&tx, pool.tournament_id, id)?.ok_or(ApiError::NotFound)?;
    let (old_start, was_finished) = (before.start, before.finished());
    let settled = before.started(now) && answers::any_on_match(&tx, id)?;
    let game = patch.apply_to(before)?;
    // Everyone's bets are public by now, so betting must not open again.
    if settled && !game.started(now) {
        return Err(ApiError::Unprocessable("Mecz już się rozpoczął.".to_owned()));
    }
    if game.start != old_start {
        reminders::forget(&tx, id)?;
    }
    matches::update(&tx, &game)?;
    // Only entering the result is news; later corrections are not.
    if !was_finished && game.finished() {
        push::match_result(&tx, pool.tournament_id, &game)?;
        app.push_signal.wake();
    }
    tx.commit()?;
    Ok(Json(detail(&app, &conn, &pool, game, &user)?))
}

/// Deletes a match, together with the bets on it as long as it has not started.
pub async fn destroy(
    State(app): State<AppState>,
    _: Admin,
    InPool(pool): InPool,
    Id(id): Id,
) -> ApiResult<StatusCode> {
    let conn = app.db.lock();
    let game = matches::find(&conn, pool.tournament_id, id)?.ok_or(ApiError::NotFound)?;
    if game.started(Utc::now()) && answers::any_on_match(&conn, id)? {
        return Err(ApiError::Unprocessable("Mecz już się rozpoczął.".to_owned()));
    }
    matches::delete(&conn, id)?;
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

pub async fn bet(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    InPool(pool): InPool,
    Id(id): Id,
    Json(request): Json<BetRequest>,
) -> ApiResult<Json<AnswerView>> {
    let mut conn = app.db.lock();
    let tx = conn.transaction()?;
    let answer = place_bet(&tx, &pool, &user, id, request.result, Utc::now())?;
    tx.commit()?;
    Ok(Json(answer.into()))
}

#[derive(Deserialize)]
pub struct LockRequest {
    locked: bool,
}

pub async fn lock(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    InPool(pool): InPool,
    Id(id): Id,
    Json(request): Json<LockRequest>,
) -> ApiResult<Json<AnswerView>> {
    let answer = set_lock(&app.db.lock(), &pool, &user, id, request.locked, Utc::now())?;
    Ok(Json(answer.into()))
}
