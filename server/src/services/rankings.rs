//! Rankings of the pools, computed once per change of the results.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use rusqlite::{Connection, Result};

use crate::domain::{self, Answer, Match, Player, Pool, Progress, Standing};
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
