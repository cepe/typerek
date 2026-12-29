use super::Settings;

#[derive(Clone, Debug)]
pub struct User {
    pub id: i64,
    pub username: String,
    /// Missing until the invitation is accepted.
    pub password_digest: Option<String>,
    pub admin: bool,
    pub fin: bool,
    pub invited_by_id: Option<i64>,
    /// Whether the invitation was accepted; only active users are ranked.
    pub active: bool,
    pub settings: Settings,
}
