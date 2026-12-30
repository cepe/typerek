use chrono::{DateTime, Utc};

use super::Settings;

#[derive(Clone, Debug)]
pub struct User {
    pub id: i64,
    pub username: String,
    /// Missing until the invitation is accepted.
    pub password_digest: Option<String>,
    pub admin: bool,
    pub invited_by_id: Option<i64>,
    /// Whether the invitation was accepted.
    pub active: bool,
    pub settings: Settings,
    /// Also changes when a deleted account is brought back.
    pub created_at: DateTime<Utc>,
}

impl User {
    /// Whether nobody can have used this account yet. An invitation sets the password, so
    /// for any other account it would let the one who sends it take the account over.
    pub fn unclaimed(&self) -> bool {
        self.password_digest.is_none() && !self.admin
    }

    /// Whether the user may send an invitation for the account of `invitee`.
    pub fn may_send_invitation_for(&self, invitee: &User) -> bool {
        self.admin || invitee.unclaimed()
    }
}
