use std::collections::HashMap;
use std::fmt::Display;
use std::str::FromStr;

use anyhow::{Context, Result, anyhow, bail, ensure};

/// A table of an old database, with every value as text.
#[derive(Debug)]
pub struct Table {
    /// Positions of the columns by name.
    columns: HashMap<String, usize>,
    rows: Vec<Vec<Option<String>>>,
}

impl Table {
    pub fn new(columns: Vec<String>, rows: Vec<Vec<Option<String>>>) -> Self {
        Self { columns: columns.into_iter().zip(0..).collect(), rows }
    }

    /// Fails if any of the columns is missing.
    pub fn require(&self, columns: &[&str]) -> Result<()> {
        for column in columns {
            ensure!(self.columns.contains_key(*column), "there is no column {column}");
        }
        Ok(())
    }

    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.rows.iter().map(|values| Row { columns: &self.columns, values })
    }
}

#[derive(Clone, Copy)]
pub struct Row<'a> {
    columns: &'a HashMap<String, usize>,
    values: &'a [Option<String>],
}

impl<'a> Row<'a> {
    /// The value, or `None` if it is NULL or there is no such column.
    pub fn text(&self, column: &str) -> Option<&'a str> {
        self.values.get(*self.columns.get(column)?)?.as_deref()
    }

    pub fn optional<T>(&self, column: &str) -> Result<Option<T>>
    where
        T: FromStr,
        T::Err: Display,
    {
        self.text(column)
            .map(|text| text.parse().map_err(|e| anyhow!("invalid {column} {text:?}: {e}")))
            .transpose()
    }

    pub fn required<T>(&self, column: &str) -> Result<T>
    where
        T: FromStr,
        T::Err: Display,
    {
        self.optional(column)?.with_context(|| format!("{column} is missing"))
    }

    /// A boolean; NULL and a missing column count as false.
    pub fn flag(&self, column: &str) -> Result<bool> {
        match self.text(column) {
            Some("t" | "1") => Ok(true),
            Some("f" | "0") | None => Ok(false),
            Some(other) => bail!("invalid {column} {other:?}"),
        }
    }
}
