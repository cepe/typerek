use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;

use super::Match;

/// Longer than any break within a tournament, during which the matches of the next stage
/// may not be known yet.
const BREAK: TimeDelta = TimeDelta::days(7);

/// A group of players competing in one tournament.
#[derive(Clone, Debug, Serialize)]
pub struct Pool {
    pub id: i64,
    #[serde(skip)]
    pub tournament_id: i64,
    /// The tournament's name.
    pub tournament: String,
    /// Tells apart the pools of a tournament that has several.
    pub name: Option<String>,
    /// How many top places are "in the money".
    pub rewarded_positions: u32,
}

impl Pool {
    pub fn title(&self) -> String {
        match &self.name {
            Some(name) => format!("{} · {name}", self.tournament),
            None => self.tournament.clone(),
        }
    }
}

/// A user's place in a pool.
#[derive(Clone, Debug)]
pub struct Participation {
    pub id: i64,
    pub user_id: i64,
    /// The name the user played under at the time.
    pub username: String,
    pub fin: bool,
}

/// Whether it still makes sense to join a tournament with these matches. Judged by the
/// time, since a match that was called off never gets a result.
pub fn open_to_newcomers(matches: &[Match], now: DateTime<Utc>) -> bool {
    matches.iter().map(|game| game.start).max().is_none_or(|last| now < last + BREAK)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::game::tests::finished;

    #[test]
    fn newcomers_are_welcome_until_a_week_after_the_last_match() {
        let matches = [finished(1, 1, 0), finished(2, 0, 0)];
        let days_later = |days| matches[1].start + TimeDelta::days(days);
        assert!(open_to_newcomers(&[], days_later(0)));
        assert!(open_to_newcomers(&matches, days_later(-30)));
        assert!(open_to_newcomers(&matches, days_later(6)));
        assert!(!open_to_newcomers(&matches, days_later(7)));
    }
}
