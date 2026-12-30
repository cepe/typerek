//! Typerek: predict the outcomes of football matches with your friends.
//!
//! The layers, each using only those before it: [`domain`] holds the rules as pure
//! functions, [`store`] the queries, [`auth`] passwords and tokens, [`services`] the
//! operations and the cached rankings. On top of them, [`api`] serves HTTP, [`push`] works
//! in the background and [`import`] loads past editions. [`app`] ties it all together.

pub mod api;
pub mod app;
pub mod auth;
pub mod config;
pub mod domain;
pub mod import;
pub mod push;
pub mod services;
pub mod store;
