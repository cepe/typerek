//! Reads the SQLite database of the first edition.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};

use super::table::Table;

pub fn read(path: &Path, tables: &[&str]) -> Result<HashMap<String, Table>> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    tables.iter().map(|name| Ok(((*name).to_owned(), read_table(&conn, name)?))).collect()
}

fn read_table(conn: &Connection, name: &str) -> Result<Table> {
    let mut statement = conn.prepare(&format!("SELECT * FROM {name}"))?;
    let columns: Vec<String> = statement.column_names().map(snake_case).collect();
    let rows = statement
        .query_map([], |row| (0..columns.len()).map(|i| Ok(to_text(row.get_ref(i)?))).collect())?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Table::new(columns, rows))
}

fn to_text(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(number) => Some(number.to_string()),
        ValueRef::Real(number) => Some(number.to_string()),
        ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
            Some(String::from_utf8_lossy(bytes).into_owned())
        }
    }
}

/// The first edition had columns such as `teamA` and `NotTie`.
fn snake_case(name: &str) -> String {
    let mut snake = String::with_capacity(name.len() + 2);
    for c in name.chars() {
        if c.is_ascii_uppercase() && !snake.is_empty() {
            snake.push('_');
        }
        snake.push(c.to_ascii_lowercase());
    }
    snake
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_column_names() {
        let names = ["teamA", "winTieA", "NotTie", "user_id"].map(snake_case);
        assert_eq!(names, ["team_a", "win_tie_a", "not_tie", "user_id"]);
    }
}
