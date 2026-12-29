use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Per-user preferences, stored as a JSON object. Missing keys take the defaults, so
/// adding a preference needs no migration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub drzewko_mode: bool,
    pub bet_lock: bool,
    /// Master switch for Web Push: on while the user has any subscribed device.
    pub push_enabled: bool,
    pub push_results: bool,
    pub push_reminders: bool,
    pub theme: Theme,
    pub favorite_user_ids: Vec<i64>,
    pub match_order_by_ranking: bool,
    pub virtual_players: bool,
    pub seed_strategy: bool,
    pub rule_strategy: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            drzewko_mode: false,
            bet_lock: false,
            push_enabled: false,
            push_results: true,
            push_reminders: true,
            theme: Theme::default(),
            favorite_user_ids: Vec::new(),
            match_order_by_ranking: false,
            virtual_players: false,
            seed_strategy: false,
            rule_strategy: false,
        }
    }
}

impl Settings {
    pub fn wants_results(&self) -> bool {
        self.push_enabled && self.push_results
    }

    pub fn wants_reminders(&self) -> bool {
        self.push_enabled && self.push_reminders
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Light,
    Dark,
    /// Dark at night.
    Auto,
}

#[derive(Debug, Error)]
#[error("unknown theme: {0}")]
pub struct UnknownTheme(String);

impl FromStr for Theme {
    type Err = UnknownTheme;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "light" => Ok(Self::Light),
            "dark" => Ok(Self::Dark),
            "auto" => Ok(Self::Auto),
            other => Err(UnknownTheme(other.to_owned())),
        }
    }
}
