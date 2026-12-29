//! Response bodies shared by several endpoints.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::app::App;
use crate::domain::{
    Answer, Bet, Match, Odds, Player, Points, Pool, Settings, Standing, User, standings,
};
use crate::store::{answers, matches, participations, users};

#[derive(Serialize)]
pub struct MatchView {
    id: i64,
    team_a: String,
    team_b: String,
    start: DateTime<Utc>,
    started: bool,
    finished: bool,
    result_a: Option<i64>,
    result_b: Option<i64>,
    odds: Odds,
    /// The viewer's own bet.
    my_answer: Option<Bet>,
    my_locked: bool,
}

impl MatchView {
    pub fn new(game: Match, mine: Option<&Answer>, now: DateTime<Utc>) -> Self {
        Self {
            started: game.started(now),
            finished: game.finished(),
            id: game.id,
            team_a: game.team_a,
            team_b: game.team_b,
            start: game.start,
            result_a: game.result_a,
            result_b: game.result_b,
            odds: game.odds,
            my_answer: mine.map(|answer| answer.bet),
            my_locked: mine.is_some_and(|answer| answer.locked),
        }
    }
}

/// A match with everyone's bets, which stay secret until it starts.
#[derive(Serialize)]
pub struct MatchDetail {
    #[serde(flatten)]
    game: MatchView,
    #[serde(skip_serializing_if = "Option::is_none")]
    participants: Option<Vec<Participant>>,
}

#[derive(Serialize)]
struct Participant {
    user: Player,
    result: Option<Bet>,
    position: usize,
    points: Points,
}

impl MatchDetail {
    /// `answers` are all bets on this match, `standings` the current ranking in the
    /// order the participants should be listed.
    pub fn new(
        game: Match,
        viewer: &User,
        answers: &[Answer],
        standings: &[Standing],
        now: DateTime<Utc>,
    ) -> Self {
        let by_user: HashMap<i64, &Answer> = answers.iter().map(|a| (a.user_id, a)).collect();
        let participants = game.started(now).then(|| {
            standings
                .iter()
                .map(|standing| Participant {
                    user: standing.user.clone(),
                    result: by_user.get(&standing.user.id).map(|answer| answer.bet),
                    position: standing.position,
                    points: standing.points,
                })
                .collect()
        });
        Self { game: MatchView::new(game, by_user.get(&viewer.id).copied(), now), participants }
    }
}

/// A started match as listed on a profile, with the bet of the profile's owner.
#[derive(Serialize)]
pub struct ProfileMatch {
    #[serde(flatten)]
    game: MatchView,
    answer: Option<Bet>,
}

impl ProfileMatch {
    /// The started matches, latest first.
    pub fn list(
        matches: Vec<Match>,
        now: DateTime<Utc>,
        bet: impl Fn(&Match) -> Option<Bet>,
    ) -> Vec<Self> {
        matches
            .into_iter()
            .rev()
            .filter(|game| game.started(now))
            .map(|game| Self { answer: bet(&game), game: MatchView::new(game, None, now) })
            .collect()
    }
}

/// A user as shown on the admin list.
#[derive(Serialize)]
pub struct UserView {
    id: i64,
    username: String,
    admin: bool,
    active: bool,
    /// Whether they have settled up for the pool; `None` if they do not take part in it.
    fin: Option<bool>,
    invited_by: Option<String>,
}

impl UserView {
    pub fn new(user: User, fin: Option<bool>, invited_by: Option<String>) -> Self {
        Self {
            id: user.id,
            username: user.username,
            admin: user.admin,
            active: user.active,
            fin,
            invited_by,
        }
    }

    pub fn load(conn: &Connection, pool_id: Option<i64>, user: User) -> rusqlite::Result<Self> {
        let inviter = user.invited_by_id.map(|id| users::find(conn, id)).transpose()?.flatten();
        let participation =
            pool_id.map(|id| participations::find(conn, id, user.id)).transpose()?.flatten();
        Ok(Self::new(user, participation.map(|p| p.fin), inviter.map(|inviter| inviter.username)))
    }
}

/// The signed-in user with the app-level constants the SPA reads once at sign-in.
#[derive(Serialize)]
pub struct CurrentUserView {
    id: i64,
    username: String,
    admin: bool,
    discord_url: Option<String>,
    settings: Settings,
}

impl CurrentUserView {
    pub fn new(app: &App, user: User) -> Self {
        Self {
            id: user.id,
            username: user.username,
            admin: user.admin,
            discord_url: app.config.discord_url.clone(),
            settings: user.settings,
        }
    }
}

/// A fresh session, returned after signing in or accepting an invitation.
#[derive(Serialize)]
pub struct Session {
    token: String,
    user: CurrentUserView,
}

impl Session {
    pub fn start(app: &App, user: User) -> super::ApiResult<Self> {
        Ok(Self {
            token: app.tokens.issue_access(&user, Utc::now())?,
            user: CurrentUserView::new(app, user),
        })
    }
}

/// The pool's ranking as of now, best first.
pub fn current_standings(conn: &Connection, pool: &Pool) -> rusqlite::Result<Vec<Standing>> {
    Ok(standings(
        &participations::players(conn, pool.id)?,
        &matches::finished(conn, pool.tournament_id)?,
        &answers::of_pool(conn, pool.id)?,
    ))
}

/// The pool's ranking as of now, listed alphabetically.
pub fn alphabetical_standings(conn: &Connection, pool: &Pool) -> rusqlite::Result<Vec<Standing>> {
    let mut standings = current_standings(conn, pool)?;
    standings.sort_by_cached_key(|s| crate::domain::collation_key(&s.user.username));
    Ok(standings)
}
