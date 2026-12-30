//! The contents of one old database, which held a single edition of the game.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use super::table::{Row, Table};
use super::{pg_dump, sqlite};
use crate::domain::{Answer, Bet, Match, Odds, Score, Settings};
use crate::store::Timestamp;

const SQLITE_MAGIC: &[u8] = b"SQLite format 3\0";
const PG_CUSTOM_MAGIC: &[u8] = b"PGDMP";
const TABLES: [&str; 3] = ["users", "matches", "answers"];
const NULLABLE_IN_MATCHES: [&str; 8] =
    ["win_a", "tie", "win_b", "win_tie_a", "win_tie_b", "not_tie", "result_a", "result_b"];

pub struct Season {
    pub users: Vec<OldUser>,
    /// In chronological order.
    pub matches: Vec<Match>,
    pub answers: Vec<OldAnswer>,
}

pub struct OldUser {
    pub id: i64,
    pub username: String,
    /// The oldest editions used another scheme, so there it is always missing.
    pub password_digest: Option<String>,
    pub admin: bool,
    pub fin: bool,
    pub invited_by_id: Option<i64>,
    pub invitation_accepted_at: Option<Timestamp>,
    pub settings: Settings,
    pub created_at: Option<Timestamp>,
}

pub struct OldAnswer {
    pub answer: Answer,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Season {
    /// Reads a `pg_dump` file or, for the first edition, a SQLite database.
    pub fn read(path: &Path) -> Result<Self> {
        let contents = fs::read(path)?;
        ensure!(
            !contents.starts_with(PG_CUSTOM_MAGIC),
            "this is a binary dump; convert it with pg_restore -f dump.sql"
        );
        let tables = if contents.starts_with(SQLITE_MAGIC) {
            sqlite::read(path, &TABLES)?
        } else {
            pg_dump::parse(str::from_utf8(&contents)?)?
        };
        let mut matches = read_table(&tables, "matches", &NULLABLE_IN_MATCHES, read_match)?;
        matches.sort_by_key(|game| (game.start, game.id));
        Ok(Self {
            users: read_table(&tables, "users", &["admin", "fin"], read_user)?,
            matches,
            answers: read_table(&tables, "answers", &[], read_answer)?,
        })
    }
}

fn read_table<T>(
    tables: &HashMap<String, Table>,
    name: &str,
    nullable: &[&str],
    read: fn(Row<'_>) -> Result<T>,
) -> Result<Vec<T>> {
    let table = tables.get(name).with_context(|| format!("there is no table {name}"))?;
    table.require(nullable)?;
    let rows: Vec<T> = table
        .rows()
        .map(|row| read(row).with_context(|| format!("{name} {:?}", row.text("id"))))
        .collect::<Result<_>>()?;
    ensure!(!rows.is_empty(), "table {name} is empty");
    Ok(rows)
}

fn read_user(row: Row<'_>) -> Result<OldUser> {
    let settings = row.text("settings").map(serde_json::from_str).transpose()?;
    Ok(OldUser {
        id: row.required("id")?,
        username: row.required::<String>("username")?.trim().to_owned(),
        password_digest: row.optional("password_digest")?,
        admin: row.flag("admin")?,
        fin: row.flag("fin")?,
        invited_by_id: row.optional("invited_by_id")?,
        invitation_accepted_at: row.optional("invitation_accepted_at")?,
        settings: settings.unwrap_or_default(),
        created_at: row.optional("created_at")?,
    })
}

fn read_match(row: Row<'_>) -> Result<Match> {
    let score = match (row.optional("result_a")?, row.optional("result_b")?) {
        (Some(a), Some(b)) => Some(Score { a, b }),
        (None, None) => None,
        _ => bail!("only one team has a result"),
    };
    Ok(Match {
        id: row.required("id")?,
        team_a: row.required("team_a")?,
        team_b: row.required("team_b")?,
        start: row.required::<Timestamp>("start")?.0,
        odds: Odds {
            win_a: row.optional("win_a")?,
            tie: row.optional("tie")?,
            win_b: row.optional("win_b")?,
            win_tie_a: row.optional("win_tie_a")?,
            win_tie_b: row.optional("win_tie_b")?,
            not_tie: row.optional("not_tie")?,
        },
        score,
    })
}

fn read_answer(row: Row<'_>) -> Result<OldAnswer> {
    let bet = Bet::ALL.get(row.required::<usize>("result")?).context("unknown bet")?;
    Ok(OldAnswer {
        answer: Answer {
            match_id: row.required("match_id")?,
            user_id: row.required("user_id")?,
            bet: *bet,
            locked: row.flag("locked")?,
        },
        created_at: row.required("created_at")?,
        updated_at: row.required("updated_at")?,
    })
}
