use std::str::FromStr;

use thiserror::Error;

use super::{Bet, Match, Points};

/// Naive strategies scored like real players, as benchmarks in the ranking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// Backs the more likely side.
    Favourite,
    /// Backs the less likely side.
    Underdog,
    /// Backs the second highest-paying of win / tie / loss.
    SecondOdds,
    /// Always bets a tie.
    Draw,
}

#[derive(Debug, Error)]
#[error("unknown strategy: {0}")]
pub struct UnknownStrategy(String);

/// What a strategy scored over a set of matches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub points: Points,
    pub accuracy: usize,
}

impl Strategy {
    pub const ALL: [Self; 4] = [Self::Favourite, Self::Underdog, Self::SecondOdds, Self::Draw];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Favourite => "favourite",
            Self::Underdog => "underdog",
            Self::SecondOdds => "second_odds",
            Self::Draw => "draw",
        }
    }

    /// The name shown in the ranking.
    pub const fn username(self) -> &'static str {
        match self {
            Self::Favourite => "Faworyt",
            Self::Underdog => "Underdog",
            Self::SecondOdds => "Drugi kurs",
            Self::Draw => "Remis",
        }
    }

    /// The bet this strategy places, or `None` when the odds it needs are missing.
    pub fn pick(self, game: &Match) -> Option<Bet> {
        match self {
            Self::Favourite => sides_by_likelihood(game).map(|[likely, _]| likely),
            Self::Underdog => sides_by_likelihood(game).map(|[_, unlikely]| unlikely),
            Self::SecondOdds => second_highest_odds(game),
            Self::Draw => Some(Bet::Tie),
        }
    }

    pub fn tally(self, matches: &[Match]) -> Tally {
        matches.iter().filter_map(|game| game.payout(self.pick(game)?)).fold(
            Tally::default(),
            |tally, payout| Tally { points: tally.points + payout, accuracy: tally.accuracy + 1 },
        )
    }
}

impl FromStr for Strategy {
    type Err = UnknownStrategy;

    fn from_str(key: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|strategy| strategy.key() == key)
            .ok_or_else(|| UnknownStrategy(key.to_owned()))
    }
}

/// Lower odds mean a more likely win; equal odds favour side A.
fn sides_by_likelihood(game: &Match) -> Option<[Bet; 2]> {
    let (win_a, win_b) = game.odds.win_a.zip(game.odds.win_b)?;
    Some(if win_a <= win_b { [Bet::WinA, Bet::WinB] } else { [Bet::WinB, Bet::WinA] })
}

fn second_highest_odds(game: &Match) -> Option<Bet> {
    let mut picks =
        [(game.odds.win_a?, Bet::WinA), (game.odds.tie?, Bet::Tie), (game.odds.win_b?, Bet::WinB)];
    // The sort is stable, so equal odds keep the 1 / X / 2 order.
    picks.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    Some(picks[1].1)
}

#[cfg(test)]
mod tests {
    use super::super::game::tests::finished;
    use super::*;

    #[test]
    fn picks_by_odds() {
        let game = finished(1, 1, 0); // odds 1.5 / 3.2 / 4.0
        let picks = Strategy::ALL.map(|strategy| strategy.pick(&game));
        assert_eq!(picks, [Bet::WinA, Bet::WinB, Bet::Tie, Bet::Tie].map(Some));
    }

    #[test]
    fn equal_odds_resolve_in_a_fixed_order() {
        let mut game = finished(1, 1, 0);
        (game.odds.win_a, game.odds.tie, game.odds.win_b) = (Some(3.0), Some(3.0), Some(3.0));
        assert_eq!(Strategy::Favourite.pick(&game), Some(Bet::WinA));
        assert_eq!(Strategy::SecondOdds.pick(&game), Some(Bet::Tie));
    }

    #[test]
    fn skips_matches_without_the_needed_odds() {
        let mut game = finished(1, 1, 0);
        game.odds.win_b = None;
        assert_eq!(Strategy::Favourite.pick(&game), None);
        assert_eq!(Strategy::Favourite.tally(&[game]), Tally::default());
    }

    #[test]
    fn tallies_hits() {
        let tally = Strategy::Favourite.tally(&[finished(1, 1, 0), finished(2, 0, 1)]);
        assert_eq!(tally, Tally { points: Points::from_odds(1.5), accuracy: 1 });
    }
}
