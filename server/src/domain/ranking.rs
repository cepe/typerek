use std::cmp::Reverse;
use std::collections::HashMap;

use serde::Serialize;

use super::{Answer, Bet, Match, Points};

/// A user as they appear in the ranking.
#[derive(Clone, Debug, Serialize)]
pub struct Player {
    pub id: i64,
    pub username: String,
}

/// One row of the ranking.
#[derive(Debug, Serialize)]
pub struct Standing {
    /// Shared by equal totals: 1, 1, 3.
    pub position: usize,
    /// Position before the most recent finished match, for the movement arrow; `None`
    /// until two matches have finished.
    pub previous_position: Option<usize>,
    pub user: Player,
    pub points: Points,
    /// Number of bets that scored.
    pub accuracy: usize,
}

/// A player's position and points after each finished match.
#[derive(Debug, Serialize)]
pub struct Progress {
    pub user: Player,
    pub positions: Vec<usize>,
    pub points: Vec<Points>,
}

#[derive(Clone, Copy, Default)]
struct Total {
    points: Points,
    accuracy: usize,
    from_last_match: Points,
}

/// Ranks the players, best first. `finished` must be in chronological order.
pub fn standings(players: &[Player], finished: &[Match], answers: &[Answer]) -> Vec<Standing> {
    let matches: HashMap<i64, &Match> = finished.iter().map(|m| (m.id, m)).collect();
    let last_match = match finished {
        [_, .., last] => Some(last.id),
        _ => None,
    };

    let mut totals: HashMap<i64, Total> = HashMap::new();
    for answer in answers {
        let payout = matches
            .get(&answer.match_id)
            .and_then(|m| m.payout(answer.bet))
            .filter(|&points| points > Points::ZERO);
        let Some(points) = payout else { continue };
        let total = totals.entry(answer.user_id).or_default();
        total.points += points;
        total.accuracy += 1;
        if last_match == Some(answer.match_id) {
            total.from_last_match = points;
        }
    }
    let totals: Vec<Total> =
        players.iter().map(|player| totals.get(&player.id).copied().unwrap_or_default()).collect();

    let previous: HashMap<usize, usize> = match last_match {
        Some(_) => {
            rank(players, |i| totals[i].points - totals[i].from_last_match).into_iter().collect()
        }
        None => HashMap::new(),
    };

    rank(players, |i| totals[i].points)
        .into_iter()
        .map(|(i, position)| Standing {
            position,
            previous_position: previous.get(&i).copied(),
            user: players[i].clone(),
            points: totals[i].points,
            accuracy: totals[i].accuracy,
        })
        .collect()
}

/// Replays the ranking match by match. `finished` must be in chronological order.
pub fn history(players: &[Player], finished: &[Match], answers: &[Answer]) -> Vec<Progress> {
    let bets: HashMap<(i64, i64), Bet> =
        answers.iter().map(|answer| ((answer.user_id, answer.match_id), answer.bet)).collect();
    let mut totals = vec![Points::ZERO; players.len()];
    let mut progress: Vec<Progress> = players
        .iter()
        .map(|player| Progress {
            user: player.clone(),
            positions: Vec::with_capacity(finished.len()),
            points: Vec::with_capacity(finished.len()),
        })
        .collect();

    for game in finished {
        for (player, total) in players.iter().zip(&mut totals) {
            *total += bets
                .get(&(player.id, game.id))
                .and_then(|&bet| game.payout(bet))
                .unwrap_or_default();
        }
        for (i, position) in rank(players, |i| totals[i]) {
            progress[i].positions.push(position);
            progress[i].points.push(totals[i]);
        }
    }
    progress
}

/// Orders players by points, then by name, as `(player index, position)` pairs.
fn rank(players: &[Player], points: impl Fn(usize) -> Points) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..players.len()).collect();
    order.sort_by_cached_key(|&i| (Reverse(points(i)), players[i].username.to_lowercase()));

    let mut ranked: Vec<(usize, usize)> = Vec::with_capacity(order.len());
    for i in order {
        let position = match ranked.last() {
            Some(&(above, position)) if points(above) == points(i) => position,
            _ => ranked.len() + 1,
        };
        ranked.push((i, position));
    }
    ranked
}

#[cfg(test)]
mod tests {
    use super::super::game::tests::finished;
    use super::*;

    fn players(names: &[&str]) -> Vec<Player> {
        (1..).zip(names).map(|(id, name)| Player { id, username: (*name).to_owned() }).collect()
    }

    fn answer(user_id: i64, match_id: i64, bet: Bet) -> Answer {
        Answer { match_id, user_id, bet, locked: false }
    }

    fn positions(standings: &[Standing]) -> Vec<(&str, usize, Option<usize>)> {
        standings
            .iter()
            .map(|s| (s.user.username.as_str(), s.position, s.previous_position))
            .collect()
    }

    #[test]
    fn equal_totals_share_a_position_and_sort_by_name() {
        let answers = [answer(1, 1, Bet::WinA), answer(3, 1, Bet::WinA), answer(2, 1, Bet::Tie)];
        let ranking = standings(&players(&["Zoe", "bob", "amy"]), &[finished(1, 1, 0)], &answers);
        assert_eq!(positions(&ranking), [("amy", 1, None), ("Zoe", 1, None), ("bob", 3, None)]);
    }

    #[test]
    fn previous_position_ignores_the_last_match() {
        let matches = [finished(1, 1, 0), finished(2, 0, 1)];
        let answers = [answer(1, 1, Bet::WinA), answer(2, 2, Bet::WinB)];
        let ranking = standings(&players(&["amy", "bob"]), &matches, &answers);
        assert_eq!(positions(&ranking), [("bob", 1, Some(2)), ("amy", 2, Some(1))]);
        assert_eq!(ranking[0].accuracy, 1);
    }

    #[test]
    fn sums_of_odds_compare_exactly() {
        // 1.1 + 2.2 != 3.3 in floating point; the totals must still tie.
        let mut matches = [finished(1, 1, 0), finished(2, 1, 0), finished(3, 1, 0)];
        for (game, odds) in matches.iter_mut().zip([1.1, 2.2, 3.3]) {
            game.odds.win_a = Some(odds);
        }
        let answers = [1, 2].map(|m| answer(1, m, Bet::WinA));
        let answers = [answers[0], answers[1], answer(2, 3, Bet::WinA)];
        let ranking = standings(&players(&["amy", "bob"]), &matches, &answers);
        assert_eq!(ranking[1].position, 1);
    }

    #[test]
    fn history_accumulates_points() {
        let matches = [finished(1, 1, 0), finished(2, 0, 1)];
        let answers = [answer(1, 1, Bet::WinA), answer(1, 2, Bet::WinB), answer(2, 2, Bet::WinB)];
        let progress = history(&players(&["amy", "bob"]), &matches, &answers);
        assert_eq!(progress[0].points, [1.5, 5.5].map(Points::from_odds));
        assert_eq!(progress[1].points, [0.0, 4.0].map(Points::from_odds));
        assert_eq!(progress[1].positions, [2, 2]);
    }
}
