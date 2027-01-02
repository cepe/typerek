//! What the application does. An operation checks the rules and makes all its changes in one
//! transaction. This layer knows nothing about HTTP; plain reads go straight to the store.

pub mod accounts;
pub mod betting;
pub mod membership;
pub mod merging;
pub mod notifications;
pub mod pools;
pub mod rankings;
pub mod reminders;
pub mod schedule;

use thiserror::Error;

use crate::domain::Pool;

pub type Result<T> = std::result::Result<T, Error>;

/// Why an operation was refused, or failed.
#[derive(Debug, Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    #[error("the match has already started")]
    MatchStarted,
    #[error("the match has not started yet")]
    MatchNotStarted,
    #[error("the match has its final result")]
    MatchFinished,
    #[error("the bet is locked")]
    BetLocked,
    #[error("there is no bet to lock")]
    NoBet,
    #[error("the username is taken")]
    UsernameTaken,
    #[error("the user does not take part in the pool")]
    NotInPool,
    #[error("the tournament is over")]
    PoolOver,
    #[error("the pool already exists")]
    PoolExists,
    #[error("the user has not set a password yet")]
    NotActivated,
    #[error("the user has placed bets")]
    UserHasBets,
    #[error("bets have been placed in the pool")]
    PoolHasBets,
    #[error("an account cannot be merged with itself")]
    SameAccount,
    #[error("both accounts belong to administrators")]
    BothAdmins,
    #[error("both accounts placed bets in the same pool")]
    PlayedTogether(Pool),
    #[error("the accounts have changed since the merge was planned")]
    PlanOutdated,
    #[error("the username {0} has been taken since the merge")]
    NameTakenSince(String),
    #[error("the invitation is invalid or has expired")]
    InvalidInvitation,
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
}
