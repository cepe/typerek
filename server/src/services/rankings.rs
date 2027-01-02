//! Rankings of the pools, computed once per change of the results.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, Result};

use crate::domain::{self, Answer, Bet, Match, Player, Points, Pool, Progress, Standing};
use crate::store::live_scores::{self, LiveScore};
use crate::store::{Revision, Revisions, answers, matches, participations};

pub struct Rankings {
    revisions: Revisions,
    standings: PoolCache<Vec<Standing>>,
    histories: PoolCache<Vec<Progress>>,
}

impl Rankings {
    pub fn new(revisions: Revisions) -> Self {
        Self { revisions, standings: PoolCache::default(), histories: PoolCache::default() }
    }

    /// The pool's ranking as of now, best first.
    pub fn standings(&self, conn: &Connection, pool: &Pool) -> Result<Arc<Vec<Standing>>> {
        self.standings.get_or_compute(pool.id, self.revisions.current(conn)?, || {
            let (players, finished, answers) = scores(conn, pool)?;
            Ok(domain::standings(&players, &finished, &answers))
        })
    }

    /// How the pool's ranking changed with every finished match.
    pub fn history(&self, conn: &Connection, pool: &Pool) -> Result<Arc<Vec<Progress>>> {
        self.histories.get_or_compute(pool.id, self.revisions.current(conn)?, || {
            let (players, finished, answers) = scores(conn, pool)?;
            Ok(domain::history(&players, &finished, &answers))
        })
    }
}

/// The matches in progress, and the ranking as it will be if those with a live score end so.
pub struct LiveRanking {
    /// Those without a score too, which do not count.
    pub matches: Vec<(Match, Option<LiveScore>)>,
    pub entries: Vec<LiveEntry>,
}

pub struct LiveEntry {
    pub standing: Standing,
    /// The bet on each of the matches in progress, in their order, and what it would score.
    pub bets: Vec<(Option<Bet>, Points)>,
}

/// Computed on every request: it is only asked for while a match is played.
pub fn live(conn: &Connection, pool: &Pool, now: DateTime<Utc>) -> Result<LiveRanking> {
    let mut scores_so_far = live_scores::of_tournament(conn, pool.tournament_id)?;
    let (players, mut counted, answers) = scores(conn, pool)?;
    let playing: Vec<(Match, Option<LiveScore>)> =
        matches::of_tournament(conn, pool.tournament_id)?
            .into_iter()
            .filter(|game| game.started(now) && !game.finished())
            .map(|game| {
                let live = scores_so_far.remove(&game.id);
                (game, live)
            })
            .collect();
    // As if they had ended with the score they have now.
    let as_ended: Vec<Match> = playing
        .iter()
        .map(|(game, live)| Match { score: live.as_ref().map(LiveScore::score), ..game.clone() })
        .collect();
    counted.extend(as_ended.iter().filter(|game| game.finished()).cloned());
    counted.sort_by_key(|game| (game.start, game.id));

    let bets: HashMap<(i64, i64), Bet> =
        answers.iter().map(|a| ((a.user_id, a.match_id), a.bet)).collect();
    let entries = domain::standings(&players, &counted, &answers)
        .into_iter()
        .map(|standing| {
            let bets = as_ended
                .iter()
                .map(|game| {
                    let bet = bets.get(&(standing.user.id, game.id)).copied();
                    (bet, bet.and_then(|bet| game.payout(bet)).unwrap_or_default())
                })
                .collect();
            LiveEntry { standing, bets }
        })
        .collect();
    Ok(LiveRanking { matches: playing, entries })
}

/// What a ranking is computed from.
fn scores(conn: &Connection, pool: &Pool) -> Result<(Vec<Player>, Vec<Match>, Vec<Answer>)> {
    Ok((
        participations::players(conn, pool.id)?,
        matches::finished(conn, pool.tournament_id)?,
        answers::of_pool(conn, pool.id)?,
    ))
}

/// Remembers a value per pool for as long as the results it was computed from stay the
/// same.
struct PoolCache<T>(Mutex<HashMap<i64, (Revision, Arc<T>)>>);

impl<T> PoolCache<T> {
    fn get_or_compute(
        &self,
        pool_id: i64,
        revision: Revision,
        compute: impl FnOnce() -> Result<T>,
    ) -> Result<Arc<T>> {
        // Holding the lock while computing saves others from doing the same work. The map
        // is never left half-changed, so poisoning can be ignored.
        let mut values = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((known, value)) = values.get(&pool_id)
            && *known == revision
        {
            return Ok(Arc::clone(value));
        }
        let value = Arc::new(compute()?);
        values.insert(pool_id, (revision, Arc::clone(&value)));
        Ok(value)
    }
}

impl<T> Default for PoolCache<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}
