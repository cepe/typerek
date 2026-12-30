use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer};

use crate::api::validation::{Field, ValidationErrors};
use crate::api::{ApiError, ApiResult};
use crate::domain::{Match, Odds, Score};
use crate::services::schedule::{Change, MatchChanges};

/// A field left out of the request keeps its value, `null` clears it.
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
    pub fn into_changes(self) -> ApiResult<MatchChanges> {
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
        let score = parse_score(self.result_a, self.result_b, &mut errors);
        errors.into_result()?;
        Ok(MatchChanges {
            team_a: self.team_a,
            team_b: self.team_b,
            start: self.start,
            win_a: self.win_a,
            tie: self.tie,
            win_b: self.win_b,
            win_tie_a: self.win_tie_a,
            win_tie_b: self.win_tie_b,
            not_tie: self.not_tie,
            score,
        })
    }

    /// A new match made of these fields, of which the teams and the start are required.
    pub fn into_match(mut self) -> ApiResult<Match> {
        let Some(start) = self.start else {
            let field = Field { key: "start", label: "Start" };
            return Err(ApiError::invalid(field, "nie może być puste"));
        };
        self.team_a.get_or_insert_default();
        self.team_b.get_or_insert_default();
        let mut game = Match {
            id: 0,
            team_a: String::new(),
            team_b: String::new(),
            start,
            odds: Odds::default(),
            score: None,
        };
        self.into_changes()?.apply_to(&mut game);
        Ok(game)
    }
}

/// The goals of both teams can only be entered, changed or cleared together.
fn parse_score(a: Change<f64>, b: Change<f64>, errors: &mut ValidationErrors) -> Change<Score> {
    let goals = match (a, b) {
        (Change::Keep, Change::Keep) => return Change::Keep,
        (Change::Set(None), Change::Set(None)) => return Change::Set(None),
        goals => goals,
    };
    let a = parse_goals(goals.0, Field { key: "result_a", label: "Wynik drużyny 1" }, errors);
    let b = parse_goals(goals.1, Field { key: "result_b", label: "Wynik drużyny 2" }, errors);
    // Without both there are errors, so the change is not going to be used.
    a.zip(b).map_or(Change::Keep, |(a, b)| Change::Set(Some(Score { a, b })))
}

/// Far more than a team has ever scored.
const MAX_GOALS: f64 = 99.0;

fn parse_goals(goals: Change<f64>, field: Field, errors: &mut ValidationErrors) -> Option<u32> {
    match goals {
        Change::Keep | Change::Set(None) => errors.require_present(field, ""),
        Change::Set(Some(goals)) if goals.fract() != 0.0 => {
            errors.add(field, "musi być liczbą całkowitą");
        }
        Change::Set(Some(goals)) if goals < 0.0 => errors.require_non_negative(field, goals),
        Change::Set(Some(goals)) if goals > MAX_GOALS => {
            errors.add(field, format!("musi być mniejsze lub równe {MAX_GOALS}"));
        }
        #[expect(clippy::cast_sign_loss, reason = "between 0 and MAX_GOALS")]
        Change::Set(Some(goals)) => return Some(goals as u32),
    }
    None
}
