//! The background work behind Web Push notifications: queueing reminders on time, and
//! delivering what the services have queued in the database.

mod client;
mod timer;
mod worker;

pub use client::{generate_key, public_key};
pub use timer::run_schedule;
pub use worker::run_worker;
