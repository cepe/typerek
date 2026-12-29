//! Persistence: SQLite setup and one module of queries per table.

pub mod answers;
pub mod matches;
pub mod outbox;
pub mod participations;
pub mod pools;
pub mod reminders;
pub mod subscriptions;
mod timestamp;
pub mod users;

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result, ensure};
use rusqlite::Connection;

pub use timestamp::Timestamp;

const MIGRATIONS: &[&str] = &[include_str!("../../migrations/001_init.sql")];

/// The application's single database connection. Queries take well under a millisecond
/// to a few milliseconds, so sharing one connection is simpler than a pool and rules
/// out write conflicts.
pub struct Db(Mutex<Connection>);

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("cannot open database {}", path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;",
        )?;
        // Fails now instead of at the first bet when the file belongs to someone else.
        conn.execute_batch("BEGIN IMMEDIATE; ROLLBACK;")
            .with_context(|| format!("cannot write to database {}", path.display()))?;
        Self::prepare(conn)
    }

    /// Opens a database that must exist already.
    pub fn open_existing(path: &Path) -> Result<Self> {
        ensure!(path.exists(), "there is no database at {}", path.display());
        Self::open(path)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        migrate(&mut conn)?;
        Ok(Self(Mutex::new(conn)))
    }

    /// A panic while holding the lock rolls back its transaction, so the connection
    /// stays usable and lock poisoning can be ignored.
    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Applies the migrations this database has not seen yet; `user_version` counts them.
fn migrate(conn: &mut Connection) -> Result<()> {
    let version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let applied = version as usize;
    ensure!(
        applied <= MIGRATIONS.len(),
        "database schema {applied} is newer than this binary supports"
    );
    for (version, sql) in (1..).zip(MIGRATIONS).skip(applied) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}
