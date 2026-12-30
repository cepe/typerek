//! Typerek: predict the outcomes of football matches with your friends.
//!
//! The layers, each using only those before it: [`domain`] holds the rules as pure
//! functions, [`store`] the queries, [`services`] the operations that change something.
//! On top of them, [`api`] serves HTTP, [`push`] delivers notifications in the background
//! and [`import`] loads past editions.

pub mod api;
pub mod app;
pub mod auth;
pub mod config;
pub mod domain;
pub mod import;
pub mod push;
pub mod services;
pub mod store;
