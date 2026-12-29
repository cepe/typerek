//! Reads plain-text dumps made by `pg_dump`.

use std::collections::HashMap;

use anyhow::{Result, bail};

use super::table::Table;

/// Finds the contents of every table in the dump.
pub fn parse(dump: &str) -> Result<HashMap<String, Table>> {
    let mut tables = HashMap::new();
    let mut lines = dump.lines();
    while let Some(line) = lines.next() {
        let Some((name, columns)) = parse_header(line) else { continue };
        let mut rows = Vec::new();
        loop {
            match lines.next() {
                Some("\\.") => break,
                Some(row) => rows.push(row.split('\t').map(unescape).collect()),
                None => bail!("the dump ends in the middle of table {name}"),
            }
        }
        let table = Table::new(columns.into_iter().map(str::to_owned).collect(), rows);
        if tables.insert(name.to_owned(), table).is_some() {
            bail!("the dump has more than one table {name}; dump a single database");
        }
    }
    Ok(tables)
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
        let dump = "SET x = 1;\nCOPY \"public\".\"users\" (\"id\", \"name\") FROM stdin;\r\n\
                    1\ta\\\\b\\tc\n2\t\\N\n\\.\nSELECT 1;\n";
        let tables = parse(dump).unwrap();
        let names: Vec<_> = tables["users"].rows().map(|row| row.text("name")).collect();
        assert_eq!(names, [Some("a\\b\tc"), None]);
    }

    #[test]
    fn rejects_truncated_and_ambiguous_dumps() {
        let table = "COPY public.users (id) FROM stdin;\n1\n";
        assert!(parse(table).is_err());
        assert!(parse(&format!("{table}\\.\n{table}\\.\n")).is_err());
    }
}
