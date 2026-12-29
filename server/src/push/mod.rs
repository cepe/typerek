//! Web Push notifications.
//!
//! Notifications are queued in the database, in the same transaction as the change
//! that caused them, and delivered by a background worker.

mod client;
mod notification;
mod reminders;
mod worker;

pub use client::generate_keys;
pub use notification::{broadcast, match_result};
pub use reminders::{remind, run_schedule};
pub use worker::{WorkerSignal, run_worker};
