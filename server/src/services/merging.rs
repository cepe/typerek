//! Merging the accounts of someone who played under different usernames, and separating them.

use rusqlite::Connection;

use super::{Error, Result};
use crate::domain::{Pool, User};
use crate::store::{answers, merges, participations, pools, users};

/// What merging two accounts would do.
pub struct Plan {
    pub kept: Side,
    pub removed: Side,
    /// The username of the merged account.
    pub username: String,
    /// Whether it could be the other account that is kept. Otherwise the one that is needed
    /// to sign in, or to administer, stays.
    pub can_swap: bool,
}

pub struct Side {
    pub user: User,
    /// Newest first.
    pub seasons: Vec<Season>,
}

/// An edition someone took part in.
pub struct Season {
    pub pool: Pool,
    /// The name they played under.
    pub username: String,
    pub has_bets: bool,
}

/// Works out how to merge two accounts, keeping the first one if possible.
pub fn plan(conn: &Connection, first: i64, second: i64) -> Result<Plan> {
    if first == second {
        return Err(Error::SameAccount);
    }
    let mut kept = side(conn, first)?;
    let mut removed = side(conn, second)?;
    if kept.user.admin && removed.user.admin {
        return Err(Error::BothAdmins);
    }
    let importance = |side: &Side| (side.user.admin, side.user.password_digest.is_some());
    if importance(&removed) > importance(&kept) {
        std::mem::swap(&mut kept, &mut removed);
    }
    // Nobody can bet twice in one league, so these are two people.
    for season in kept.seasons.iter().filter(|season| season.has_bets) {
        if removed.seasons.iter().any(|other| other.has_bets && other.pool.id == season.pool.id) {
            return Err(Error::PlayedTogether(season.pool.clone()));
        }
    }
    // Of two participations in the same pool, the one with bets stays.
    let newest = |side: &Side| side.seasons.first().map(|s| (s.pool.id, s.has_bets));
    let named = if newest(&removed) > newest(&kept) { &removed } else { &kept };
    Ok(Plan {
        username: named.user.username.clone(),
        can_swap: importance(&kept) == importance(&removed),
        kept,
        removed,
    })
}

fn side(conn: &Connection, id: i64) -> Result<Side> {
    let user = users::find(conn, id)?.ok_or(Error::NotFound)?;
    let mut seasons = Vec::new();
    for pool in pools::all(conn)? {
        if let Some(participation) = participations::find(conn, pool.id, id)? {
            let has_bets = !answers::of_user(conn, pool.id, id)?.is_empty();
            seasons.push(Season { pool, username: participation.username, has_bets });
        }
    }
    Ok(Side { user, seasons })
}

/// Merges the account `removed` into `kept`, as the plan for them says. Past seasons keep the
/// names they were played under. Returns the merged account.
pub fn merge(conn: &mut Connection, kept: i64, removed: i64) -> Result<User> {
    let tx = conn.transaction()?;
    let plan = plan(&tx, kept, removed)?;
    // Someone has set a password since the plan was shown.
    if plan.kept.user.id != kept {
        return Err(Error::PlanOutdated);
    }
    let takeover = merges::take_over(&tx, kept, removed)?;
    users::replace_favorite(&tx, removed, kept)?;
    users::delete(&tx, removed)?;
    users::rename(&tx, kept, &plan.username)?;
    merges::create(&tx, &plan.kept.user, &plan.removed.user, &takeover)?;
    let user = users::find(&tx, kept)?.ok_or(Error::NotFound)?;
    tx.commit()?;
    Ok(user)
}

/// Undoes the last merge into the account. Returns the restored account, which has no
/// password, as it is not known whose the old one was, and no roles.
pub fn undo(conn: &mut Connection, kept: i64, merge_id: i64) -> Result<User> {
    let tx = conn.transaction()?;
    let user = users::find(&tx, kept)?.ok_or(Error::NotFound)?;
    let merge =
        merges::latest(&tx, kept)?.filter(|merge| merge.id == merge_id).ok_or(Error::NotFound)?;
    if user.username != merge.kept_username {
        ensure_free(&tx, &merge.kept_username)?;
        users::rename(&tx, kept, &merge.kept_username)?;
    }
    ensure_free(&tx, &merge.removed_username)?;
    let restored = users::restore(&tx, merge.removed_id, &merge.removed_username)?;
    merges::give_back(&tx, kept, restored.id, &merge.takeover)?;
    merges::delete(&tx, merge.id)?;
    tx.commit()?;
    Ok(restored)
}

fn ensure_free(conn: &Connection, username: &str) -> Result<()> {
    match users::find_by_username(conn, username)? {
        Some(_) => Err(Error::NameTakenSince(username.to_owned())),
        None => Ok(()),
    }
}
