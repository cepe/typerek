use anyhow::Result;
use tokio::task::spawn_blocking;

use crate::domain::NewPassword;

/// Hashes and verifies passwords off the async threads, since bcrypt is slow by design.
#[derive(Clone)]
pub struct Passwords {
    cost: u32,
    /// Checked when there is no real digest, so response times do not reveal which
    /// usernames exist.
    decoy: String,
}

impl Passwords {
    pub const DEFAULT_COST: u32 = 12;

    pub fn new(cost: u32) -> Result<Self> {
        Ok(Self { cost, decoy: bcrypt::hash("decoy", cost)? })
    }

    pub async fn hash(&self, password: NewPassword) -> Result<String> {
        let cost = self.cost;
        Ok(spawn_blocking(move || bcrypt::hash(password.into_inner(), cost)).await??)
    }

    /// Whether the password matches; always `false` without a digest.
    pub async fn verify(&self, password: String, digest: Option<String>) -> Result<bool> {
        let known = digest.is_some();
        let digest = digest.unwrap_or_else(|| self.decoy.clone());
        let matches = spawn_blocking(move || bcrypt::verify(password, &digest)).await??;
        Ok(known && matches)
    }
}
