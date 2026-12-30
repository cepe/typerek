use std::cmp::Ordering;

use chrono::{DateTime, Utc};

use super::{Bet, Odds, Points};

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub id: i64,
    pub team_a: String,
    pub team_b: String,
    pub start: DateTime<Utc>,
    pub odds: Odds,
    pub result_a: Option<i64>,
    pub result_b: Option<i64>,
}

impl Match {
    /// The same match with its teams swapped.
    #[must_use]
    pub fn mirrored(&self) -> Self {
        let odds = |bet: Bet| self.odds.get(bet.mirrored());
        Self {
            id: self.id,
            team_a: self.team_b.clone(),
            team_b: self.team_a.clone(),
            start: self.start,
            odds: Odds {
                win_a: odds(Bet::WinA),
                tie: odds(Bet::Tie),
                win_b: odds(Bet::WinB),
                win_tie_a: odds(Bet::WinTieA),
                win_tie_b: odds(Bet::WinTieB),
                not_tie: odds(Bet::NotTie),
            },
            result_a: self.result_b,
            result_b: self.result_a,
        }
    }

    pub fn started(&self, now: DateTime<Utc>) -> bool {
        self.start < now
    }

    /// A result may be entered before the planned start, which closes the betting too.
    pub fn open_for_bets(&self, now: DateTime<Utc>) -> bool {
        !self.started(now) && !self.finished()
    }

    pub fn finished(&self) -> bool {
        self.score().is_some()
    }

    pub fn score(&self) -> Option<(i64, i64)> {
        self.result_a.zip(self.result_b)
    }

    /// The bets that won; empty while the match is unfinished.
    pub fn winning_bets(&self) -> &'static [Bet] {
        match self.score().map(|(a, b)| a.cmp(&b)) {
            None => &[],
            Some(Ordering::Greater) => &[Bet::WinA, Bet::WinTieA, Bet::NotTie],
            Some(Ordering::Less) => &[Bet::WinB, Bet::WinTieB, Bet::NotTie],
            Some(Ordering::Equal) => &[Bet::Tie, Bet::WinTieA, Bet::WinTieB],
        }
    }

    /// What the bet scored: `None` if it lost or its outcome had no odds.
    pub fn payout(&self, bet: Bet) -> Option<Points> {
        self.winning_bets()
            .contains(&bet)
            .then(|| self.odds.get(bet))
            .flatten()
            .map(Points::from_odds)
            .filter(|&points| points > Points::ZERO)
    }

    /// The most a single bet on this match could have scored.
    pub fn max_payout(&self) -> Points {
        self.winning_bets().iter().filter_map(|&bet| self.payout(bet)).max().unwrap_or_default()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A match with distinct odds, finished with the given score.
    pub(crate) fn finished(id: i64, result_a: i64, result_b: i64) -> Match {
        Match {
            id,
            team_a: "A".into(),
            team_b: "B".into(),
            start: DateTime::from_timestamp(id * 3600, 0).unwrap(),
            odds: Odds {
                win_a: Some(1.5),
                tie: Some(3.2),
                win_b: Some(4.0),
                win_tie_a: Some(1.1),
                win_tie_b: Some(2.1),
                not_tie: Some(1.2),
            },
            result_a: Some(result_a),
            result_b: Some(result_b),
        }
    }

    #[test]
    fn pays_the_odds_of_winning_bets_only() {
        let game = finished(1, 2, 0);
        assert_eq!(game.payout(Bet::WinA), Some(Points::from_odds(1.5)));
        assert_eq!(game.payout(Bet::WinTieA), Some(Points::from_odds(1.1)));
        assert_eq!(game.payout(Bet::Tie), None);
        assert_eq!(game.max_payout(), Points::from_odds(1.5));
        assert_eq!(finished(1, 1, 1).max_payout(), Points::from_odds(3.2));
    }

    #[test]
    fn an_outcome_with_zero_odds_scores_nothing() {
        let mut game = finished(1, 2, 0);
        game.odds.win_a = Some(0.0);
        assert_eq!(game.payout(Bet::WinA), None);
    }

    #[test]
    fn an_unfinished_match_pays_nothing() {
        let game = Match { result_b: None, ..finished(1, 2, 0) };
        assert!(!game.finished());
        assert_eq!(game.payout(Bet::WinA), None);
        assert_eq!(game.max_payout(), Points::ZERO);
    }
}
