use std::sync::Arc;

use anyhow::{Context, Result};
use rusqlite::{Connection, Result as DbResult};

use crate::cache::PoolCache;
use crate::config::Config;
use crate::domain::{self, Answer, Match, Player, Pool, Progress, Standing};
use crate::passwords::Passwords;
use crate::push::WorkerSignal;
use crate::store::{Db, answers, matches, participations};
use crate::tokens::Tokens;

/// Everything request handlers and background tasks share.
pub struct App {
    pub config: Config,
    pub db: Db,
    pub tokens: Tokens,
    pub passwords: Passwords,
    pub push_signal: WorkerSignal,
    standings: PoolCache<Vec<Standing>>,
    histories: PoolCache<Vec<Progress>>,
}

pub type AppState = Arc<App>;

impl App {
    pub fn new(config: Config, db: Db, passwords: Passwords) -> Result<AppState> {
        Ok(Arc::new(Self {
            tokens: Tokens::new(&config.secret).context("invalid SECRET_KEY_BASE")?,
            push_signal: WorkerSignal::default(),
            standings: PoolCache::default(),
            histories: PoolCache::default(),
            passwords,
            db,
            config,
        }))
    }

    /// The pool's ranking as of now, best first.
    pub fn standings(&self, conn: &Connection, pool: &Pool) -> DbResult<Arc<Vec<Standing>>> {
        self.standings.get_or_compute(pool.id, self.db.revision(conn)?, || {
            let (players, finished, answers) = scores(conn, pool)?;
            Ok(domain::standings(&players, &finished, &answers))
        })
    }

    /// How the pool's ranking changed with every finished match.
    pub fn history(&self, conn: &Connection, pool: &Pool) -> DbResult<Arc<Vec<Progress>>> {
        self.histories.get_or_compute(pool.id, self.db.revision(conn)?, || {
            let (players, finished, answers) = scores(conn, pool)?;
            Ok(domain::history(&players, &finished, &answers))
        })
    }
}

/// What a ranking is computed from.
fn scores(conn: &Connection, pool: &Pool) -> DbResult<(Vec<Player>, Vec<Match>, Vec<Answer>)> {
    Ok((
        participations::players(conn, pool.id)?,
        matches::finished(conn, pool.tournament_id)?,
        answers::of_pool(conn, pool.id)?,
    ))
}
