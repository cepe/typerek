//! One-off import of past editions, each of which had a database of its own.
//!
//! A manifest lists the editions in chronological order. A CSV file says which person
//! hides behind each username, since people changed theirs between editions.

mod pg_dump;
mod season;
mod sqlite;
mod table;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use csv::Trim;
use rusqlite::{Connection, Transaction, params};
use serde::Deserialize;

use crate::domain::{Answer, Match, Player, Points, Pool, Settings, standings};
use crate::store::{Timestamp, answers, matches, participations, pools};
use season::{OldUser, Season};

/// Paths are relative to the manifest.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    /// CSV with the columns `osoba` (person), `nick` (username) and `edycje` (editions,
    /// separated by spaces).
    players: String,
    /// The edition whose accounts, with passwords and settings, are carried over.
    accounts: String,
    editions: Vec<Edition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edition {
    /// As used in the CSV.
    id: String,
    dump: String,
    tournament: String,
    pool: Option<String>,
    #[serde(default)]
    rewarded_positions: u32,
}

#[derive(Deserialize)]
struct PlayerRow {
    osoba: String,
    nick: String,
    edycje: String,
}

/// The person behind each username, by edition and lowercase username: the list does not
/// tell apart different spellings of a name.
struct People(HashMap<(String, String), String>);

impl People {
    fn read(path: &Path) -> Result<Self> {
        let mut people = HashMap::new();
        let mut spellings = HashMap::new();
        for row in csv::ReaderBuilder::new().trim(Trim::All).from_path(path)?.deserialize() {
            let PlayerRow { osoba, nick, edycje } = row?;
            let spelling = spellings.entry(osoba.to_lowercase()).or_insert_with(|| osoba.clone());
            ensure!(*spelling == osoba, "{spelling} and {osoba} differ only in case");
            for edition in edycje.split_whitespace() {
                let duplicate =
                    people.insert((edition.to_owned(), nick.to_lowercase()), osoba.clone());
                ensure!(duplicate.is_none(), "{nick} is listed twice for edition {edition}");
            }
        }
        Ok(Self(people))
    }

    fn find(&self, edition: &str, username: &str) -> Result<&str> {
        self.0
            .get(&(edition.to_owned(), username.to_lowercase()))
            .map(String::as_str)
            .with_context(|| format!("{username} of edition {edition} is not on the players list"))
    }
}

/// Imports all editions into an empty database, all or nothing, and describes them.
pub fn run(conn: &mut Connection, manifest: &Path) -> Result<Vec<String>> {
    let directory = manifest.parent().unwrap_or(Path::new(""));
    let manifest: Manifest = serde_json::from_slice(&fs::read(manifest)?)?;
    let people = People::read(&directory.join(&manifest.players)).context("players list")?;
    let editions: Vec<(&Edition, Season)> = manifest
        .editions
        .iter()
        .map(|edition| {
            let season = Season::read(&directory.join(&edition.dump))
                .with_context(|| format!("cannot read {}", edition.dump))?;
            Ok((edition, season))
        })
        .collect::<Result<_>>()?;

    let tx = conn.transaction()?;
    let occupied: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM users) OR EXISTS (SELECT 1 FROM tournaments)",
        [],
        |row| row.get(0),
    )?;
    ensure!(!occupied, "the database is not empty");

    let (edition, season) = editions
        .iter()
        .find(|(edition, _)| edition.id == manifest.accounts)
        .context("the edition to take the accounts from is not listed")?;
    let mut accounts = Accounts { tx: &tx, people: &people, ids: HashMap::new() };
    accounts.carry_over(edition, season)?;

    let mut summary: Vec<String> = editions
        .iter()
        .map(|(edition, season)| {
            import_edition(&tx, edition, season, &mut accounts)
                .with_context(|| format!("cannot import edition {}", edition.id))
        })
        .collect::<Result<_>>()?;
    summary.push(describe_uninvited(&tx)?);
    tx.commit()?;
    Ok(summary)
}

/// Lists the accounts nobody can sign in to yet. A name that should not be there hints at
/// a mistake in the players list.
fn describe_uninvited(conn: &Connection) -> Result<String> {
    let names: Vec<String> = conn
        .prepare("SELECT username FROM users WHERE password_digest IS NULL ORDER BY username")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(format!("{} accounts without a password: {}", names.len(), names.join(", ")))
}

/// The accounts created so far, by person.
struct Accounts<'a> {
    tx: &'a Transaction<'a>,
    people: &'a People,
    ids: HashMap<String, i64>,
}

impl Accounts<'_> {
    /// Copies the accounts of an edition as they are, with their ids, which the settings
    /// refer to.
    fn carry_over(&mut self, edition: &Edition, season: &Season) -> Result<()> {
        let ids: HashSet<i64> = season.users.iter().map(|user| user.id).collect();
        self.tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
        for user in &season.users {
            let settings = Settings {
                // Browsers have to subscribe to the new server first.
                push_enabled: false,
                favorite_user_ids: user
                    .settings
                    .favorite_user_ids
                    .iter()
                    .copied()
                    .filter(|id| ids.contains(id))
                    .collect(),
                ..user.settings.clone()
            };
            ensure!(
                user.password_digest.is_some() || user.invitation_accepted_at.is_none(),
                "{} has no password",
                user.username
            );
            let person = self.people.find(&edition.id, &user.username)?;
            self.tx.execute(
                "INSERT INTO users (id, username, password_digest, admin, invited_by_id,
                                    invitation_accepted_at, settings, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![
                    user.id,
                    user.username,
                    user.password_digest,
                    user.admin,
                    // The inviter may have been deleted.
                    user.invited_by_id.filter(|id| ids.contains(id)),
                    user.invitation_accepted_at,
                    settings,
                    user.created_at.unwrap_or_else(Timestamp::now),
                ],
            )?;
            let namesake = self.ids.insert(person.to_owned(), user.id);
            ensure!(namesake.is_none(), "{person} has two accounts in edition {}", edition.id);
        }
        Ok(())
    }

    /// The account of the person who played as `user`. People missing from the carried
    /// over accounts get one without a password; an administrator can invite them.
    fn of(&mut self, edition: &Edition, user: &OldUser) -> Result<i64> {
        let person = self.people.find(&edition.id, &user.username)?;
        if let Some(id) = self.ids.get(person) {
            return Ok(*id);
        }
        let created_at = user.created_at.unwrap_or_else(Timestamp::now);
        self.tx
            .execute(
                "INSERT INTO users (username, created_at, updated_at) VALUES (?1, ?2, ?2)",
                params![person, created_at],
            )
            .with_context(|| format!("cannot create an account for {person}"))?;
        let id = self.tx.last_insert_rowid();
        self.ids.insert(person.to_owned(), id);
        Ok(id)
    }
}

/// Imports a season: everyone who placed a bet, the matches and the bets.
fn import_edition(
    tx: &Transaction<'_>,
    edition: &Edition,
    season: &Season,
    accounts: &mut Accounts<'_>,
) -> Result<String> {
    let pool = pools::create(
        tx,
        &edition.tournament,
        edition.pool.as_deref(),
        edition.rewarded_positions,
    )?;

    let bettors: HashSet<i64> = season.answers.iter().map(|old| old.answer.user_id).collect();
    let mut players = HashMap::new();
    for user in season.users.iter().filter(|user| bettors.contains(&user.id)) {
        let account = accounts.of(edition, user)?;
        let participation: i64 = tx
            .query_row(
                "INSERT INTO participations (pool_id, user_id, username, fin)
                 VALUES (?1, ?2, ?3, ?4) RETURNING id",
                params![pool.id, account, user.username, user.fin],
                |row| row.get(0),
            )
            .with_context(|| format!("{} is someone who already takes part", user.username))?;
        players.insert(user.id, participation);
    }

    let games = import_matches(tx, &pool, &season.matches)?;
    for old in &season.answers {
        let game = games.get(&old.answer.match_id).context("a bet on an unknown match")?;
        let bet = if game.mirrored { old.answer.bet.mirrored() } else { old.answer.bet };
        let player = players.get(&old.answer.user_id).context("a bet of an unknown user")?;
        tx.prepare_cached(
            "INSERT INTO answers (match_id, participation_id, result, locked,
                                  created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?
        .execute(params![
            game.id,
            player,
            bet,
            old.answer.locked,
            old.created_at,
            old.updated_at
        ])?;
    }

    verify(tx, &pool, season, &bettors)
}

/// Where a match of the old database ended up.
struct Imported {
    id: i64,
    /// The stored match has the teams the other way round.
    mirrored: bool,
}

/// Imports the matches, by their old ids. The pools of one tournament share theirs, so
/// for all but the first the matches must be there already.
fn import_matches(
    tx: &Transaction<'_>,
    pool: &Pool,
    old: &[Match],
) -> Result<HashMap<i64, Imported>> {
    let existing = matches::of_tournament(tx, pool.tournament_id)?;
    if existing.is_empty() {
        return old
            .iter()
            .map(|game| {
                let id = matches::create(tx, pool.tournament_id, game)?;
                Ok((game.id, Imported { id, mirrored: false }))
            })
            .collect();
    }
    ensure!(existing.len() == old.len(), "the pools of the tournament have different matches");
    old.iter()
        .map(|game| {
            let shared = existing.iter().find_map(|other| {
                let same = |game: &Match| Match { id: other.id, ..game.clone() } == *other;
                let mirrored = !same(game);
                (!mirrored || same(&game.mirrored())).then_some(Imported { id: other.id, mirrored })
            });
            let shared = shared.with_context(|| {
                let Match { team_a, team_b, start, .. } = game;
                format!("{team_a} – {team_b} of {start} differs from the other pool's")
            })?;
            Ok((game.id, shared))
        })
        .collect()
}

/// Checks that the ranking is the same as the one computed from the old database, and
/// describes the edition.
fn verify(
    conn: &Connection,
    pool: &Pool,
    season: &Season,
    bettors: &HashSet<i64>,
) -> Result<String> {
    // Name, position, points and hits.
    type Row = (String, usize, Points, usize);
    let ranking = |players: &[Player], finished: &[Match], answers: &[Answer]| {
        let mut rows: Vec<Row> = standings(players, finished, answers)
            .into_iter()
            .map(|s| (s.user.username, s.position, s.points, s.accuracy))
            .collect();
        rows.sort();
        rows
    };

    let players: Vec<Player> = season
        .users
        .iter()
        .filter(|user| bettors.contains(&user.id))
        .map(|user| Player { id: user.id, username: user.username.clone() })
        .collect();
    let old_answers: Vec<Answer> = season.answers.iter().map(|old| old.answer).collect();
    let finished: Vec<Match> = season.matches.iter().filter(|m| m.finished()).cloned().collect();
    let expected = ranking(&players, &finished, &old_answers);
    let imported = ranking(
        &participations::players(conn, pool.id)?,
        &matches::finished(conn, pool.tournament_id)?,
        &answers::of_pool(conn, pool.id)?,
    );
    ensure!(expected == imported, "the imported ranking differs from the original");

    let winners: Vec<&str> =
        expected.iter().filter(|(_, position, ..)| *position == 1).map(|row| &*row.0).collect();
    let name = pool.name.as_ref().map(|name| format!(" ({name})")).unwrap_or_default();
    Ok(format!(
        "{}{name}: {} players, {} matches, {} bets, won by {}",
        pool.tournament,
        players.len(),
        season.matches.len(),
        season.answers.len(),
        winners.join(" and ")
    ))
}
