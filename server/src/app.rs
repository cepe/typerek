use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::sync::Notify;

use crate::auth::{Passwords, Tokens};
use crate::config::Config;
use crate::services::rankings::Rankings;
use crate::store::Db;

/// Everything request handlers and background tasks share.
pub struct App {
    pub config: Config,
    pub db: Db,
    pub tokens: Tokens,
    pub passwords: Passwords,
    pub rankings: Rankings,
    /// Wakes the push worker when messages may have been queued.
    pub outbox_changed: Notify,
}

pub type AppState = Arc<App>;

impl App {
    pub fn new(config: Config, db: Db, passwords: Passwords) -> Result<AppState> {
        Ok(Arc::new(Self {
            tokens: Tokens::new(&config.secret).context("invalid SECRET_KEY_BASE")?,
            passwords,
            rankings: Rankings::new(db.revisions()),
            outbox_changed: Notify::new(),
            db,
            config,
        }))
    }
}
