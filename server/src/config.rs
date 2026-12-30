use std::env;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::{Context, Result, anyhow};

/// Settings read from the environment.
#[derive(Clone, Debug)]
pub struct Config {
    /// Only this machine can connect by default, as a reverse proxy should be in front.
    pub listen_address: IpAddr,
    pub port: u16,
    /// Whether to believe `X-Forwarded-For` from any address, not only from this machine.
    pub trust_forwarded_for: bool,
    pub database_path: PathBuf,
    /// Directory with a built SPA to serve instead of the one in the binary.
    pub public_dir: Option<PathBuf>,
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
            listen_address: parsed("LISTEN_ADDRESS", Ipv4Addr::LOCALHOST.into())?,
            port: parsed("PORT", 8000)?,
            trust_forwarded_for: parsed("TRUST_FORWARDED_FOR", false)?,
            database_path: database_path()?,
            public_dir: optional("PUBLIC_DIR").map(Into::into),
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
