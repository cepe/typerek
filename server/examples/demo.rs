//! Fills `demo.sqlite3` with demo data, replacing what it had: `cargo run --example demo`.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result};
use typerek::auth::Passwords;
use typerek::domain::{NewPassword, Username};
use typerek::services::accounts;
use typerek::store::Db;

const DATABASE: &str = "demo.sqlite3";
const PASSWORD: &str = "demo-haslo-123";

#[tokio::main]
async fn main() -> Result<()> {
    // A fixed name, so that this can never replace a real database.
    for suffix in ["", "-wal", "-shm"] {
        match fs::remove_file(format!("{DATABASE}{suffix}")) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                return Err(error).context("is a server still using the demo database?");
            }
            _ => {}
        }
    }
    let db = Db::open(Path::new(DATABASE))?;
    let digest = Passwords::new(Passwords::DEFAULT_COST)?
        .hash(NewPassword::new(PASSWORD.to_owned())?)
        .await?;
    let mut conn = db.lock();
    accounts::create_admin(&mut conn, &Username::new("Ania-admin")?, &digest)?;
    conn.execute_batch(include_str!("../demo/data.sql"))?;
    println!(
        "{DATABASE} is ready. Sign in as Ania-admin (administrator) or Bartek, password {PASSWORD}."
    );
    Ok(())
}
