use std::mem;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer};

use crate::api::validation::{Field, ValidationErrors};
use crate::api::{ApiError, ApiResult};
use crate::domain::{Match, Odds};

/// A change to a nullable field: left out of the request, or set (`null` clears it).
#[derive(Clone, Copy, Default)]
enum Change<T> {
    #[default]
    Keep,
    Set(Option<T>),
}

impl<T> Change<T> {
    fn map<U>(self, convert: impl FnOnce(T) -> U) -> Change<U> {
        match self {
            Self::Keep => Change::Keep,
            Self::Set(value) => Change::Set(value.map(convert)),
        }
    }

    fn apply_to(self, field: &mut Option<T>) {
        if let Self::Set(value) = self {
            *field = value;
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Change<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::deserialize(deserializer).map(Self::Set)
    }
}

/// The fields of a match to change.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct MatchPatch {
    team_a: Option<String>,
    team_b: Option<String>,
    start: Option<DateTime<Utc>>,
    win_a: Change<f64>,
    tie: Change<f64>,
    win_b: Change<f64>,
    win_tie_a: Change<f64>,
    win_tie_b: Change<f64>,
    not_tie: Change<f64>,
    result_a: Change<f64>,
    result_b: Change<f64>,
}

impl MatchPatch {
    pub fn validate(&self) -> ApiResult<()> {
        let mut errors = ValidationErrors::default();
        let teams = [("team_a", "Drużyna 1", &self.team_a), ("team_b", "Drużyna 2", &self.team_b)];
        for (key, label, team) in teams {
            if let Some(name) = team {
                errors.require_text(Field { key, label }, name);
            }
        }
        let odds = [
            ("win_a", "Kurs 1", self.win_a),
            ("tie", "Kurs X", self.tie),
            ("win_b", "Kurs 2", self.win_b),
            ("win_tie_a", "Kurs 1X", self.win_tie_a),
            ("win_tie_b", "Kurs X2", self.win_tie_b),
            ("not_tie", "Kurs 12", self.not_tie),
        ];
        for (key, label, change) in odds {
            if let Change::Set(Some(number)) = change {
                errors.require_non_negative(Field { key, label }, number);
            }
        }
        let results = [
            ("result_a", "Wynik drużyny 1", self.result_a),
            ("result_b", "Wynik drużyny 2", self.result_b),
        ];
        for (key, label, change) in results {
            if let Change::Set(Some(number)) = change {
                let field = Field { key, label };
                if number.fract() == 0.0 {
                    errors.require_non_negative(field, number);
                } else {
                    errors.add(field, "musi być liczbą całkowitą");
                }
            }
        }
        errors.into_result()
    }

    /// Expects a valid patch.
    pub fn apply_to(self, game: &mut Match) {
        game.team_a = self.team_a.unwrap_or_else(|| mem::take(&mut game.team_a));
        game.team_b = self.team_b.unwrap_or_else(|| mem::take(&mut game.team_b));
        game.start = self.start.unwrap_or(game.start);
        self.win_a.apply_to(&mut game.odds.win_a);
        self.tie.apply_to(&mut game.odds.tie);
        self.win_b.apply_to(&mut game.odds.win_b);
        self.win_tie_a.apply_to(&mut game.odds.win_tie_a);
        self.win_tie_b.apply_to(&mut game.odds.win_tie_b);
        self.not_tie.apply_to(&mut game.odds.not_tie);
        self.result_a.map(|goals| goals as i64).apply_to(&mut game.result_a);
        self.result_b.map(|goals| goals as i64).apply_to(&mut game.result_b);
    }

    /// A new match made of these fields, of which the teams and the start are required.
    pub fn into_match(mut self) -> ApiResult<Match> {
        let start = self.start.ok_or_else(|| {
            ApiError::invalid(Field { key: "start", label: "Start" }, "nie może być puste")
        })?;
        self.team_a.get_or_insert_default();
        self.team_b.get_or_insert_default();
        self.validate()?;
        let mut game = Match {
            id: 0,
            team_a: String::new(),
            team_b: String::new(),
            start,
            odds: Odds::default(),
            result_a: None,
            result_b: None,
        };
        self.apply_to(&mut game);
        Ok(game)
    }
}
