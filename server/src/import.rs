//! One-off import of the PostgreSQL database used by the Rails version.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, ToSql, Transaction, params, params_from_iter};

use crate::domain::{Bet, Settings};
use crate::store::Timestamp;

/// Row counts per imported table.
pub struct Summary(Vec<(&'static str, usize)>);

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (table, rows) in &self.0 {
            writeln!(f, "{table}: {rows}")?;
        }
        Ok(())
    }
}

/// How a column's text representation in the dump maps to SQLite.
#[derive(Clone, Copy)]
enum Kind {
    Text,
    Integer,
    Real,
    Bool,
    Timestamp,
    Bet,
    Settings,
}

struct Table {
    name: &'static str,
    columns: &'static [(&'static str, Kind)],
    /// Absent from dumps that predate the feature.
    optional: bool,
}

/// In dependency order.
const TABLES: [Table; 5] = [
    Table {
        name: "users",
        columns: &[
            ("id", Kind::Integer),
            ("username", Kind::Text),
            ("password_digest", Kind::Text),
            ("admin", Kind::Bool),
            ("fin", Kind::Bool),
            ("invited_by_id", Kind::Integer),
            ("invitation_accepted_at", Kind::Timestamp),
            ("settings", Kind::Settings),
            ("created_at", Kind::Timestamp),
            ("updated_at", Kind::Timestamp),
        ],
        optional: false,
    },
    Table {
        name: "matches",
        columns: &[
            ("id", Kind::Integer),
            ("team_a", Kind::Text),
            ("team_b", Kind::Text),
            ("start", Kind::Timestamp),
            ("win_a", Kind::Real),
            ("tie", Kind::Real),
            ("win_b", Kind::Real),
            ("win_tie_a", Kind::Real),
            ("win_tie_b", Kind::Real),
            ("not_tie", Kind::Real),
            ("result_a", Kind::Integer),
            ("result_b", Kind::Integer),
            ("created_at", Kind::Timestamp),
            ("updated_at", Kind::Timestamp),
        ],
        optional: false,
    },
    Table {
        name: "answers",
        columns: &[
            ("id", Kind::Integer),
            ("match_id", Kind::Integer),
            ("user_id", Kind::Integer),
            ("result", Kind::Bet),
            ("locked", Kind::Bool),
            ("created_at", Kind::Timestamp),
            ("updated_at", Kind::Timestamp),
        ],
        optional: false,
    },
    Table {
        name: "push_subscriptions",
        columns: &[
            ("id", Kind::Integer),
            ("user_id", Kind::Integer),
            ("endpoint", Kind::Text),
            ("p256dh", Kind::Text),
            ("auth", Kind::Text),
            ("user_agent", Kind::Text),
            ("created_at", Kind::Timestamp),
            ("updated_at", Kind::Timestamp),
        ],
        optional: true,
    },
    Table {
        name: "match_reminders",
        columns: &[
            ("id", Kind::Integer),
            ("user_id", Kind::Integer),
            ("match_id", Kind::Integer),
            ("window_hours", Kind::Integer),
            ("created_at", Kind::Timestamp),
            ("updated_at", Kind::Timestamp),
        ],
        optional: true,
    },
];

type Value = Box<dyn ToSql>;

impl Kind {
    fn convert(self, text: &str) -> Result<Value> {
        Ok(match self {
            Self::Text => Box::new(text.to_owned()),
            Self::Integer => Box::new(text.parse::<i64>()?),
            Self::Real => Box::new(text.parse::<f64>()?),
            Self::Bool => match text {
                "t" => Box::new(true),
                "f" => Box::new(false),
                other => bail!("invalid boolean {other}"),
            },
            Self::Timestamp => Box::new(text.parse::<Timestamp>()?),
            Self::Bet => {
                let bet = Bet::ALL.get(text.parse::<usize>()?).context("unknown bet")?;
                Box::new(*bet)
            }
            Self::Settings => Box::new(serde_json::from_str::<Settings>(text)?),
        })
    }
}

/// Imports a plain-text dump made by `pg_dump` or `pg_dumpall`, all or nothing.
pub fn pg_dump(conn: &mut Connection, path: &Path) -> Result<Summary> {
    let dump =
        fs::read_to_string(path).with_context(|| format!("cannot read dump {}", path.display()))?;
    let copied = parse_copies(&dump)?;

    let tx = conn.transaction()?;
    let users: i64 = tx.query_row("SELECT count(*) FROM users", [], |row| row.get(0))?;
    ensure!(users == 0, "the target database already contains users");

    // Rows may refer to users that come later in the dump.
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    let mut counts = Vec::new();
    for table in &TABLES {
        let rows = match copied.get(table.name) {
            Some(copy) => insert(&tx, table, copy)
                .with_context(|| format!("cannot import table {}", table.name))?,
            None if table.optional => 0,
            None => bail!("the dump has no table {}", table.name),
        };
        counts.push((table.name, rows));
    }
    // Rails kept references to inviters who had been deleted.
    tx.execute(
        "UPDATE users SET invited_by_id = NULL WHERE invited_by_id NOT IN (SELECT id FROM users)",
        [],
    )?;
    restore_sequences(&tx, &dump)?;
    tx.commit()?;
    Ok(Summary(counts))
}

fn insert(tx: &Transaction<'_>, table: &Table, copy: &Copy<'_>) -> Result<usize> {
    // Columns missing from older dumps take their defaults.
    let present: HashSet<&str> = copy.columns.iter().copied().collect();
    let columns: Vec<_> = table.columns.iter().filter(|(name, _)| present.contains(name)).collect();
    let names: Vec<&str> = columns.iter().map(|(name, _)| *name).collect();
    let sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        table.name,
        names.join(", "),
        vec!["?"; names.len()].join(", ")
    );
    let mut statement = tx.prepare(&sql)?;

    for row in &copy.rows {
        let values = columns
            .iter()
            .map(|(name, kind)| {
                let index = copy.columns.iter().position(|column| column == name);
                let text = index.and_then(|i| row.get(i)).context("row is too short")?;
                match text {
                    Some(text) => kind.convert(text).with_context(|| format!("column {name}")),
                    None => Ok(Box::new(None::<String>) as Value),
                }
            })
            .collect::<Result<Vec<Value>>>()?;
        statement.execute(params_from_iter(values))?;
    }
    Ok(copy.rows.len())
}

/// Continues numbering where PostgreSQL left off, so ids of deleted rows, which others
/// may still refer to, are never given out again.
fn restore_sequences(tx: &Transaction<'_>, dump: &str) -> Result<()> {
    let mut statement =
        tx.prepare("UPDATE sqlite_sequence SET seq = max(seq, ?2) WHERE name = ?1")?;
    for (table, last_id) in dump.lines().filter_map(parse_sequence) {
        statement.execute(params![table, last_id])?;
    }
    Ok(())
}

/// Parses `SELECT pg_catalog.setval('public.users_id_seq', 102, true);`.
fn parse_sequence(line: &str) -> Option<(&str, i64)> {
    let (sequence, rest) = line.strip_prefix("SELECT pg_catalog.setval('")?.split_once("', ")?;
    let table = sequence.rsplit('.').next()?.trim_matches('"').strip_suffix("_id_seq")?;
    let (last_id, _) = rest.split_once(',')?;
    Some((table, last_id.parse().ok()?))
}

/// The contents of one `COPY … FROM stdin` block.
#[derive(Debug, Default, PartialEq)]
struct Copy<'a> {
    columns: Vec<&'a str>,
    rows: Vec<Vec<Option<String>>>,
}

fn parse_copies(dump: &str) -> Result<HashMap<&str, Copy<'_>>> {
    let mut copies = HashMap::new();
    let mut lines = dump.lines();
    while let Some(line) = lines.next() {
        let Some((table, columns)) = parse_header(line) else { continue };
        let mut rows = Vec::new();
        loop {
            match lines.next() {
                Some("\\.") => break,
                Some(row) => rows.push(row.split('\t').map(unescape).collect()),
                None => bail!("the dump ends in the middle of table {table}"),
            }
        }
        copies.insert(table, Copy { columns, rows });
    }
    Ok(copies)
}

/// Parses `COPY public.users (id, username) FROM stdin;`, with or without quotes.
fn parse_header(line: &str) -> Option<(&str, Vec<&str>)> {
    let (table, rest) = line.strip_prefix("COPY ")?.split_once(" (")?;
    let columns = rest.strip_suffix(") FROM stdin;")?;
    let table = table.rsplit('.').next()?;
    Some((trim_quotes(table), columns.split(", ").map(trim_quotes).collect()))
}

fn trim_quotes(name: &str) -> &str {
    name.trim_matches('"')
}

/// Decodes a field of PostgreSQL's text format; `\N` is NULL.
fn unescape(field: &str) -> Option<String> {
    if field == "\\N" {
        return None;
    }
    let mut text = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => text.extend(chars.next().map(|escaped| match escaped {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            })),
            c => text.push(c),
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_copy_blocks() {
        let dump = "SET x = 1;\nCOPY \"public\".\"users\" (\"id\", \"name\") FROM stdin;\n\
                    1\ta\\\\b\\tc\n2\t\\N\n\\.\nSELECT 1;\n";
        let copies = parse_copies(dump).unwrap();
        let users = &copies["users"];
        assert_eq!(users.columns, ["id", "name"]);
        assert_eq!(users.rows[0][1].as_deref(), Some("a\\b\tc"));
        assert_eq!(users.rows[1][1], None);
    }

    #[test]
    fn parses_sequences() {
        let line = "SELECT pg_catalog.setval('public.users_id_seq', 102, true);";
        assert_eq!(parse_sequence(line), Some(("users", 102)));
        assert_eq!(parse_sequence("SELECT 1;"), None);
    }

    #[test]
    fn rejects_truncated_dumps() {
        assert!(parse_copies("COPY public.users (id) FROM stdin;\n1\n").is_err());
    }
}
