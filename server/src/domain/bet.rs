use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bet {
    WinA,
    Tie,
    WinB,
    WinTieA,
    WinTieB,
    NotTie,
}

#[derive(Debug, Error)]
#[error("unknown bet: {0}")]
pub struct UnknownBet(String);

impl Bet {
    pub const ALL: [Self; 6] =
        [Self::WinA, Self::Tie, Self::WinB, Self::WinTieA, Self::WinTieB, Self::NotTie];

    /// The same bet on the match with its teams swapped.
    #[must_use]
    pub const fn mirrored(self) -> Self {
        match self {
            Self::WinA => Self::WinB,
            Self::WinB => Self::WinA,
            Self::WinTieA => Self::WinTieB,
            Self::WinTieB => Self::WinTieA,
            Self::Tie | Self::NotTie => self,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WinA => "win_a",
            Self::Tie => "tie",
            Self::WinB => "win_b",
            Self::WinTieA => "win_tie_a",
            Self::WinTieB => "win_tie_b",
            Self::NotTie => "not_tie",
        }
    }
}

impl fmt::Display for Bet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Bet {
    type Err = UnknownBet;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|bet| bet.as_str() == text)
            .ok_or_else(|| UnknownBet(text.to_owned()))
    }
}

/// What each bet pays; an outcome may have no odds yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Odds {
    pub win_a: Option<f64>,
    pub tie: Option<f64>,
    pub win_b: Option<f64>,
    pub win_tie_a: Option<f64>,
    pub win_tie_b: Option<f64>,
    pub not_tie: Option<f64>,
}

impl Odds {
    pub const fn get(&self, bet: Bet) -> Option<f64> {
        match bet {
            Bet::WinA => self.win_a,
            Bet::Tie => self.tie,
            Bet::WinB => self.win_b,
            Bet::WinTieA => self.win_tie_a,
            Bet::WinTieB => self.win_tie_b,
            Bet::NotTie => self.not_tie,
        }
    }
}

/// A user's bet on a match.
#[derive(Clone, Copy, Debug)]
pub struct Answer {
    pub match_id: i64,
    pub user_id: i64,
    pub bet: Bet,
    /// Protected by its owner against accidental changes.
    pub locked: bool,
}
