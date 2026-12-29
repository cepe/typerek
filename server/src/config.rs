use std::env;
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::{Context, Result, anyhow};

/// Settings read from the environment.
#[derive(Clone, Debug)]
pub struct Config {
    pub port: u16,
    pub database_path: PathBuf,
    /// Directory with the built SPA.
    pub public_dir: PathBuf,
    /// Signs access and invitation tokens.
    pub secret: String,
    /// The address users open, for links in invitations; by default it is taken from the
    /// request headers.
    pub public_url: Option<String>,
    /// Community invite, revealed only to signed-in users.
    pub discord_url: Option<String>,
    /// Push notifications are disabled without it.
    pub vapid: Option<Vapid>,
}

/// Identifies this server to the browsers' push services.
#[derive(Clone, Debug)]
pub struct Vapid {
    pub private_key: String,
    pub subject: String,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            port: parsed("PORT", 8000)?,
            database_path: database_path()?,
            public_dir: parsed("PUBLIC_DIR", "public".into())?,
            secret: optional("SECRET_KEY_BASE").context("SECRET_KEY_BASE must be set")?,
            public_url: optional("PUBLIC_URL"),
            discord_url: optional("TYPEREK_DISCORD_URL"),
            vapid: optional("VAPID_PRIVATE_KEY").map(|private_key| Vapid {
                private_key,
                subject: optional("VAPID_SUBJECT")
                    .unwrap_or_else(|| "mailto:typerek@example.com".to_owned()),
            }),
        })
    }
}

/// Commands that only work on the database need no other setting.
pub fn database_path() -> Result<PathBuf> {
    parsed("DATABASE_PATH", "typerek.sqlite3".into())
}

/// The variable's value; blank counts as unset.
pub fn optional(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn parsed<T>(name: &str, default: T) -> Result<T>
where
    T: FromStr,
    T::Err: std::fmt::Display,
{
    optional(name).map_or(Ok(default), |value| {
        value.parse().map_err(|e| anyhow!("invalid {name}={value}: {e}"))
    })
}
