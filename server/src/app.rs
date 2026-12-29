use std::sync::Arc;

use anyhow::{Context, Result};

use crate::config::Config;
use crate::passwords::Passwords;
use crate::push::WorkerSignal;
use crate::store::Db;
use crate::tokens::Tokens;

/// Everything request handlers and background tasks share.
pub struct App {
    pub config: Config,
    pub db: Db,
    pub tokens: Tokens,
    pub passwords: Passwords,
    pub push_signal: WorkerSignal,
}

pub type AppState = Arc<App>;

impl App {
    pub fn new(config: Config, db: Db, passwords: Passwords) -> Result<AppState> {
        Ok(Arc::new(Self {
            tokens: Tokens::new(&config.secret).context("invalid SECRET_KEY_BASE")?,
            push_signal: WorkerSignal::default(),
            passwords,
            db,
            config,
        }))
    }
}
