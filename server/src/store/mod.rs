//! Persistence: SQLite setup and one module of queries per table.

pub mod answers;
pub mod live_scores;
pub mod matches;
pub mod merges;
pub mod outbox;
pub mod participations;
pub mod pools;
pub mod reminders;
pub mod roles;
pub mod subscriptions;
mod timestamp;
pub mod users;

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};

pub use timestamp::Timestamp;

/// Real databases have been through these, so change the schema only by adding another one.
const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/001_init.sql"),
    include_str!("../../migrations/002_roles.sql"),
    include_str!("../../migrations/003_pool_invitations.sql"),
    include_str!("../../migrations/004_account_merges.sql"),
    include_str!("../../migrations/005_direct_membership.sql"),
    include_str!("../../migrations/006_live_scores.sql"),
];

/// The application's single database connection. Requests hold it for about a
/// millisecond, so sharing one is simpler than a pool and rules out write conflicts.
pub struct Db {
    conn: Mutex<Connection>,
    revisions: Revisions,
}

/// Tells the revisions of the data that rankings are computed from.
#[derive(Clone, Default)]
pub struct Revisions {
    /// Counts the changes of matches and participants made, or taken back, through the
    /// application's own connection. Bets are left out: they only count once their match has
    /// a result, and by then they are closed.
    changes: Arc<AtomicU64>,
}

impl Revisions {
    /// The revision of what can now be read through the application's connection.
    pub fn current(&self, conn: &Connection) -> rusqlite::Result<Revision> {
        let others = conn.query_row("PRAGMA data_version", [], |row| row.get(0))?;
        Ok(Revision { own: self.changes.load(Ordering::Relaxed), others })
    }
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

    pub fn open_in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Self> {
        // SQLite changes a table by rebuilding it. With the foreign keys enforced, dropping
        // the old one would delete everything that refers to it.
        conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
        migrate(&mut conn, MIGRATIONS)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        // A transaction that starts with reading could not wait for another process to finish
        // writing once it needs to write itself.
        conn.set_transaction_behavior(TransactionBehavior::Immediate);

        let revisions = Revisions::default();
        let rollbacks = Arc::clone(&revisions.changes);
        conn.rollback_hook(Some(move || {
            rollbacks.fetch_add(1, Ordering::Relaxed);
        }))?;
        let counter = Arc::clone(&revisions.changes);
        conn.update_hook(Some(move |_, _: &str, table: &str, _| {
            if matches!(table, "matches" | "participations") {
                counter.fetch_add(1, Ordering::Relaxed);
            }
        }))?;
        Ok(Self { conn: Mutex::new(conn), revisions })
    }

    /// A panic while holding the lock rolls back its transaction, so the connection
    /// stays usable and lock poisoning can be ignored.
    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn revisions(&self) -> Revisions {
        self.revisions.clone()
    }

    /// Fails if the database cannot be read.
    pub fn check(&self) -> rusqlite::Result<()> {
        self.lock().query_row("SELECT count(*) FROM tournaments", [], |_| Ok(()))
    }
}

/// Writes a consistent copy of a database to a new file, also while a server uses it. The
/// schema stays as it is, so a copy made before an update suits the previous version.
pub fn backup(path: &Path, file: &str) -> Result<()> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("cannot open database {}", path.display()))?;
    conn.execute_batch("PRAGMA busy_timeout = 5000;")?;
    conn.execute("VACUUM INTO ?", [file])?;
    Ok(())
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
    fn those_who_had_not_answered_an_invitation_take_part() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn, &MIGRATIONS[..4]).unwrap();
        conn.execute_batch(
            "INSERT INTO users (id, username, created_at, updated_at)
             VALUES (1, 'amy', '', ''), (2, 'bob', '', '');
             INSERT INTO tournaments (id, name) VALUES (1, 'over'), (2, 'on'), (3, 'empty');
             INSERT INTO pools (id, tournament_id) VALUES (1, 1), (2, 2), (3, 3);
             INSERT INTO matches (tournament_id, team_a, team_b, start, created_at, updated_at)
             VALUES (1, 'A', 'B', '2020-01-01 00:00:00.000000', '', ''),
                    (2, 'A', 'B', '2020-01-01 00:00:00.000000', '', ''),
                    (2, 'A', 'B', '2999-01-01 00:00:00.000000', '', '');
             INSERT INTO participations (pool_id, user_id, username, fin) VALUES (2, 2, 'b', 1);
             INSERT INTO pool_invitations VALUES (1, 1), (2, 1), (2, 2), (3, 1);",
        )
        .unwrap();
        migrate(&mut conn, MIGRATIONS).unwrap();
        let players: Vec<(i64, String, bool)> = conn
            .prepare("SELECT pool_id, username, fin FROM participations ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let amy = |pool| (pool, "amy".to_owned(), false);
        assert_eq!(players, [(2, "b".to_owned(), true), amy(2), amy(3)]);
    }

    fn in_new_directory(test: impl FnOnce(&Path)) {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let name =
            format!("typerek-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir(&dir).unwrap();
        test(&dir);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Two connections to one database file, as if held by two processes.
    fn with_two_connections(test: impl FnOnce(&Db, &Db)) {
        in_new_directory(|dir| {
            let path = dir.join("test.sqlite3");
            test(&Db::open(&path).unwrap(), &Db::open(&path).unwrap());
        });
    }

    #[test]
    fn a_backup_keeps_the_schema_of_an_older_version() {
        in_new_directory(|dir| {
            let path = dir.join("test.sqlite3");
            let version = |conn: &Connection| {
                conn.query_row::<u32, _, _>("PRAGMA user_version", [], |row| row.get(0)).unwrap()
            };
            {
                let mut conn = Connection::open(&path).unwrap();
                conn.execute_batch("PRAGMA journal_mode = WAL;").unwrap();
                migrate(&mut conn, &MIGRATIONS[..1]).unwrap();
                conn.execute(CHANGE, []).unwrap();
                // While the older version runs, and after it has stopped.
                backup(&path, dir.join("running").to_str().unwrap()).unwrap();
            }
            backup(&path, dir.join("stopped").to_str().unwrap()).unwrap();
            assert!(backup(&path, dir.join("stopped").to_str().unwrap()).is_err());
            assert!(backup(&dir.join("missing"), dir.join("x").to_str().unwrap()).is_err());
            assert_eq!(version(&Connection::open(&path).unwrap()), 1);
            for copy in ["running", "stopped"] {
                let copy = dir.join(copy);
                assert_eq!(version(&Connection::open(&copy).unwrap()), 1);
                // It is complete, and the current version can take over from it.
                let db = Db::open(&copy).unwrap();
                assert_eq!(version(&db.lock()) as usize, MIGRATIONS.len());
                let count = "SELECT count(*) FROM tournaments";
                assert_eq!(db.lock().query_row::<i64, _, _>(count, [], |r| r.get(0)).unwrap(), 1);
            }
        });
    }

    const CHANGE: &str = "INSERT INTO tournaments (name) VALUES ('x')";

    #[test]
    fn the_revision_notices_other_processes() {
        with_two_connections(|db, other| {
            let revision = || db.revisions().current(&db.lock()).unwrap();
            let before = revision();
            assert!(before == revision());
            other.lock().execute(CHANGE, []).unwrap();
            assert!(before != revision());
        });
    }

    #[test]
    fn the_revision_notices_a_rollback() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.lock();
        conn.execute(CHANGE, []).unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO matches (tournament_id, team_a, team_b, start, created_at, updated_at)
             VALUES (1, 'A', 'B', '', '', '')",
            [],
        )
        .unwrap();
        let within = db.revisions().current(&tx).unwrap();
        tx.rollback().unwrap();
        assert!(within != db.revisions().current(&conn).unwrap());
    }

    #[test]
    fn a_transaction_waits_for_another_process_to_finish_writing() {
        with_two_connections(|db, other| {
            let other = other.lock();
            other.execute_batch("BEGIN IMMEDIATE").unwrap();
            std::thread::scope(|scope| {
                let bet = scope.spawn(|| {
                    let mut conn = db.lock();
                    let tx = conn.transaction()?;
                    tx.query_row("SELECT count(*) FROM users", [], |_| Ok(()))?;
                    tx.execute(CHANGE, [])?;
                    tx.commit()
                });
                std::thread::sleep(std::time::Duration::from_millis(100));
                other.execute_batch("COMMIT").unwrap();
                bet.join().unwrap().unwrap();
            });
        });
    }
}
