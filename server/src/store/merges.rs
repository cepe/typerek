//! Accounts merged into others, with what it takes to separate them again.

use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Result, Row, ToSql, params};
use serde::{Deserialize, Serialize};

use super::{Timestamp, participations, pool_invitations, roles};
use crate::domain::User;

/// What one account took over from another. Everything is listed by id.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Takeover {
    participations: Vec<i64>,
    /// Participations without bets, dropped because the other account is in the same pool.
    dropped: Vec<Dropped>,
    /// Pools the account was invited to.
    invitations: Vec<i64>,
    /// Invitations dropped because they had no use any more.
    needless_invitations: Vec<NeedlessInvitation>,
    /// Pools it could invite to.
    inviter: Vec<i64>,
    /// Tournaments whose matches it could manage.
    scorekeeper: Vec<i64>,
    /// Users it had invited.
    invitees: Vec<i64>,
    invited_by: Option<i64>,
    /// Earlier merges into it.
    merges: Vec<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Dropped {
    id: i64,
    pool_id: i64,
    username: String,
    fin: bool,
    /// Whether it belonged to the account that was kept.
    of_kept: bool,
    /// Whether the participation that stayed was marked as settled only because of this one.
    fin_passed_on: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct NeedlessInvitation {
    pool_id: i64,
    /// Whether it belonged to the account that was kept.
    of_kept: bool,
}

impl ToSql for Takeover {
    fn to_sql(&self, target: Assign) -> Result<()> {
        serde_json::to_string(self)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?
            .to_sql(target)
    }
}

impl FromSql for Takeover {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_str(value.as_str()?).map_err(FromSqlError::other)
    }
}

pub struct Merge {
    pub id: i64,
    pub removed_id: i64,
    pub kept_username: String,
    pub removed_username: String,
    pub takeover: Takeover,
}

fn from_row(row: &Row<'_>) -> Result<Merge> {
    Ok(Merge {
        id: row.get("id")?,
        removed_id: row.get("removed_id")?,
        kept_username: row.get("kept_username")?,
        removed_username: row.get("removed_username")?,
        takeover: row.get("takeover")?,
    })
}

/// The last merge into the account that has not been undone.
pub fn latest(conn: &Connection, user_id: i64) -> Result<Option<Merge>> {
    conn.prepare_cached("SELECT * FROM account_merges WHERE user_id = ? ORDER BY id DESC LIMIT 1")?
        .query_row([user_id], from_row)
        .optional()
}

/// Records a merge of accounts, given as they were before it.
pub fn create(conn: &Connection, kept: &User, removed: &User, takeover: &Takeover) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO account_merges
             (user_id, removed_id, kept_username, removed_username, takeover, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )?
    .execute(params![
        kept.id,
        removed.id,
        kept.username,
        removed.username,
        takeover,
        Timestamp::now()
    ])?;
    Ok(())
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM account_merges WHERE id = ?")?.execute([id])?;
    Ok(())
}

/// Hands everything of the user `removed` over to `kept`. In a pool with both of them, only
/// one may have placed bets.
pub fn take_over(conn: &Connection, kept: i64, removed: i64) -> Result<Takeover> {
    let both = [kept, removed];
    let dropped = drop_duplicates(conn, kept, removed)?;
    let participations =
        ids(conn, "UPDATE participations SET user_id = ?1 WHERE user_id = ?2 RETURNING id", both)?;
    let needless_invitations = drop_needless_invitations(conn, kept, removed)?;
    let takeover = Takeover {
        participations,
        dropped,
        needless_invitations,
        invitations: ids(
            conn,
            "UPDATE pool_invitations SET user_id = ?1 WHERE user_id = ?2 RETURNING pool_id",
            both,
        )?,
        inviter: ids(
            conn,
            "SELECT pool_id FROM inviters WHERE user_id = ?2 AND pool_id NOT IN
                 (SELECT pool_id FROM inviters WHERE user_id = ?1)",
            both,
        )?,
        scorekeeper: ids(
            conn,
            "SELECT tournament_id FROM scorekeepers WHERE user_id = ?2 AND tournament_id NOT IN
                 (SELECT tournament_id FROM scorekeepers WHERE user_id = ?1)",
            both,
        )?,
        invitees: ids(
            conn,
            "UPDATE users SET invited_by_id = nullif(?1, id) WHERE invited_by_id = ?2 RETURNING id",
            both,
        )?,
        invited_by: conn
            .prepare_cached("SELECT invited_by_id FROM users WHERE id = ?")?
            .query_row([removed], |row| row.get(0))?,
        merges: ids(
            conn,
            "UPDATE account_merges SET user_id = NULL WHERE user_id = ? RETURNING id",
            [removed],
        )?,
    };
    for &pool_id in &takeover.inviter {
        roles::set_inviter(conn, pool_id, kept, true)?;
    }
    for &tournament_id in &takeover.scorekeeper {
        roles::set_scorekeeper(conn, tournament_id, kept, true)?;
    }
    Ok(takeover)
}

/// Gives back to the user `restored` what `kept` has once taken over, as far as it is still
/// there. The roles are only taken away: `restored` has no password, so they would go to
/// whoever gets hold of the invitation.
pub fn give_back(conn: &Connection, kept: i64, restored: i64, takeover: &Takeover) -> Result<()> {
    let each = |sql: &str, ids: &[i64]| -> Result<()> {
        let mut statement = conn.prepare_cached(sql)?;
        for id in ids {
            statement.execute([kept, restored, *id])?;
        }
        Ok(())
    };
    each(
        "UPDATE participations SET user_id = ?2 WHERE user_id = ?1 AND id = ?3",
        &takeover.participations,
    )?;
    each(
        "UPDATE pool_invitations SET user_id = ?2 WHERE user_id = ?1 AND pool_id = ?3",
        &takeover.invitations,
    )?;
    each(
        "UPDATE users SET invited_by_id = ?2 WHERE id = ?3 AND (invited_by_id = ?1 OR id = ?1)",
        &takeover.invitees,
    )?;
    each(
        "UPDATE account_merges SET user_id = ?2 WHERE user_id IS NULL AND id = ?3",
        &takeover.merges,
    )?;
    for &pool_id in &takeover.inviter {
        roles::set_inviter(conn, pool_id, kept, false)?;
    }
    for &tournament_id in &takeover.scorekeeper {
        roles::set_scorekeeper(conn, tournament_id, kept, false)?;
    }
    for dropped in &takeover.dropped {
        let (owner, other) = if dropped.of_kept { (kept, restored) } else { (restored, kept) };
        // Earlier merges may refer to it, so it gets its id back.
        conn.prepare_cached(
            "INSERT INTO participations (id, pool_id, user_id, username, fin)
             VALUES (?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
        )?
        .execute(params![
            dropped.id,
            dropped.pool_id,
            owner,
            dropped.username,
            dropped.fin
        ])?;
        if dropped.fin_passed_on {
            participations::set_fin(conn, dropped.pool_id, other, false)?;
        }
    }
    for invitation in &takeover.needless_invitations {
        let owner = if invitation.of_kept { kept } else { restored };
        pool_invitations::create(conn, invitation.pool_id, owner)?;
    }
    conn.prepare_cached(
        "UPDATE users SET invited_by_id = (SELECT id FROM users WHERE id = ?2) WHERE id = ?1",
    )?
    .execute(params![restored, takeover.invited_by])?;
    Ok(())
}

/// Leaves one participation in each pool that both users take part in: the one with bets.
fn drop_duplicates(conn: &Connection, kept: i64, removed: i64) -> Result<Vec<Dropped>> {
    // The participation that stays, whether it is settled, and the one to drop.
    let duplicates: Vec<(i64, bool, Dropped)> = conn
        .prepare_cached(
            "SELECT k.pool_id, k.id, k.username, k.fin, r.id, r.username, r.fin,
                    EXISTS (SELECT 1 FROM answers WHERE participation_id = r.id)
             FROM participations k JOIN participations r ON r.pool_id = k.pool_id
             WHERE k.user_id = ? AND r.user_id = ?",
        )?
        .query_map([kept, removed], |row| {
            let of_kept = row.get(7)?;
            let (drops, stays) = if of_kept { (1, 4) } else { (4, 1) };
            let (fin, stays_fin): (bool, bool) = (row.get(drops + 2)?, row.get(stays + 2)?);
            let dropped = Dropped {
                id: row.get(drops)?,
                pool_id: row.get(0)?,
                username: row.get(drops + 1)?,
                fin,
                of_kept,
                fin_passed_on: fin && !stays_fin,
            };
            Ok((row.get(stays)?, stays_fin || fin, dropped))
        })?
        .collect::<Result<_>>()?;
    for (stays, fin, dropped) in &duplicates {
        conn.execute("DELETE FROM participations WHERE id = ?", [dropped.id])?;
        conn.execute("UPDATE participations SET fin = ?2 WHERE id = ?1", params![stays, fin])?;
    }
    Ok(duplicates.into_iter().map(|(_, _, dropped)| dropped).collect())
}

/// Drops the invitations to pools in which `kept`, who has the participations of both by
/// now, takes part, and one of each two to the same pool.
fn drop_needless_invitations(
    conn: &Connection,
    kept: i64,
    removed: i64,
) -> Result<Vec<NeedlessInvitation>> {
    let of_kept = ids(
        conn,
        "DELETE FROM pool_invitations WHERE user_id = ?1 AND pool_id IN
             (SELECT pool_id FROM participations WHERE user_id = ?1) RETURNING pool_id",
        [kept],
    )?;
    let of_removed = ids(
        conn,
        "DELETE FROM pool_invitations WHERE user_id = ?2 AND pool_id IN
             (SELECT pool_id FROM participations WHERE user_id = ?1
              UNION SELECT pool_id FROM pool_invitations WHERE user_id = ?1) RETURNING pool_id",
        [kept, removed],
    )?;
    let needless = |of_kept| move |pool_id| NeedlessInvitation { pool_id, of_kept };
    let of_removed = of_removed.into_iter().map(needless(false));
    Ok(of_kept.into_iter().map(needless(true)).chain(of_removed).collect())
}

fn ids<const N: usize>(conn: &Connection, sql: &str, params: [i64; N]) -> Result<Vec<i64>> {
    conn.prepare_cached(sql)?
        .query_map(rusqlite::params_from_iter(params), |row| row.get(0))?
        .collect()
}
