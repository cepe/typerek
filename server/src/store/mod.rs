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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result, ensure};
use rusqlite::Connection;

pub use timestamp::Timestamp;

const MIGRATIONS: &[&str] = &[include_str!("../../migrations/001_init.sql")];

/// The application's single database connection. Requests take a few milliseconds,
/// the summaries of all pools some tens, so sharing one connection is simpler than a pool and rules
/// out write conflicts.
pub struct Db {
    conn: Mutex<Connection>,
    /// Counts the changes made through this connection to the tables that rankings are
    /// computed from. Bets are not among them: they only count once their match has a
    /// result, and by then they are closed.
    changes: Arc<AtomicU64>,
}

/// Identifies a state of the matches and the participants. As long as it stays the same,
/// so do the rankings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Revision {
    own: u64,
    /// Changes whenever another process, such as the `sqlite3` shell, writes anything.
    others: i64,
}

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
        // SQLite changes a table by rebuilding it. With the foreign keys enforced, dropping
        // the old one would delete everything that refers to it.
        conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
        migrate(&mut conn, MIGRATIONS)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let changes = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&changes);
        conn.update_hook(Some(move |_, _: &str, table: &str, _| {
            if matches!(table, "matches" | "participations") {
                counter.fetch_add(1, Ordering::Relaxed);
            }
        }))?;
        Ok(Self { conn: Mutex::new(conn), changes })
    }

    /// A panic while holding the lock rolls back its transaction, so the connection
    /// stays usable and lock poisoning can be ignored.
    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the locked connection, so that the revision fits what is read through it.
    pub fn revision(&self, conn: &Connection) -> rusqlite::Result<Revision> {
        let others = conn.query_row("PRAGMA data_version", [], |row| row.get(0))?;
        Ok(Revision { own: self.changes.load(Ordering::Relaxed), others })
    }
}

/// Applies the migrations this database has not seen yet; `user_version` counts them.
fn migrate(conn: &mut Connection, migrations: &[&str]) -> Result<()> {
    let version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let applied = version as usize;
    ensure!(
        applied <= migrations.len(),
        "database schema {applied} is newer than this binary supports"
    );
    for (version, sql) in (1..).zip(migrations).skip(applied) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        let dangling = tx.prepare("PRAGMA foreign_key_check")?.exists([])?;
        ensure!(!dangling, "migration {version} leaves references to missing rows");
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebuilding_a_table_keeps_what_refers_to_it() {
        let mut conn = Connection::open_in_memory().unwrap();
        let first = "CREATE TABLE a (id INTEGER PRIMARY KEY);
                     CREATE TABLE b (a_id INTEGER REFERENCES a (id) ON DELETE CASCADE);
                     INSERT INTO a VALUES (1); INSERT INTO b VALUES (1);";
        let rebuild = "CREATE TABLE new (id INTEGER PRIMARY KEY, name TEXT);
                       INSERT INTO new (id) SELECT id FROM a;
                       DROP TABLE a; ALTER TABLE new RENAME TO a;";
        let break_reference = "DELETE FROM a;";
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        migrate(&mut conn, &[first, rebuild]).unwrap();
        let count = |conn: &Connection| {
            conn.query_row::<i64, _, _>("SELECT count(*) FROM b", [], |row| row.get(0)).unwrap()
        };
        assert_eq!(count(&conn), 1);
        assert!(migrate(&mut conn, &[first, rebuild, break_reference]).is_err());
        assert!(conn.prepare("SELECT 1 FROM a").unwrap().exists([]).unwrap());
    }

    #[test]
    fn the_revision_notices_other_processes() {
        let path = std::env::temp_dir().join(format!("typerek-{}.sqlite3", std::process::id()));
        let (db, other) = (Db::open(&path).unwrap(), Db::open(&path).unwrap());
        let revision = || db.revision(&db.lock()).unwrap();
        let before = revision();
        assert!(before == revision());
        other.lock().execute("INSERT INTO tournaments (name) VALUES ('x')", []).unwrap();
        assert!(before != revision());
        std::fs::remove_file(path).unwrap();
    }
}
