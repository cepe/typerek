//! The rules of the game: pure types and functions, no I/O.

mod bet;
mod collation;
mod credentials;
mod game;
mod points;
mod pool;
mod ranking;
mod settings;
mod strategy;
mod user;

pub use bet::{Answer, Bet, Odds, UnknownBet};
pub use collation::collation_key;
pub use credentials::{InvalidPassword, InvalidUsername, NewPassword, Username};
pub use game::{Match, Score};
pub use points::Points;
pub use pool::{Participation, Pool, open_to_newcomers};
pub use ranking::{Player, Progress, Standing, history, standings};
pub use settings::{Settings, Theme, UnknownTheme};
pub use strategy::{Strategy, Tally, UnknownStrategy};
pub use user::User;
