use serde::Serialize;

/// A group of players competing in one tournament.
#[derive(Clone, Debug, Serialize)]
pub struct Pool {
    pub id: i64,
    #[serde(skip)]
    pub tournament_id: i64,
    /// The tournament's name.
    pub tournament: String,
    /// Tells apart the pools of a tournament that has several.
    pub name: Option<String>,
    /// How many top places are "in the money".
    pub rewarded_positions: u32,
}

/// A user's place in a pool.
#[derive(Clone, Debug)]
pub struct Participation {
    pub id: i64,
    pub user_id: i64,
    /// The name the user played under at the time.
    pub username: String,
    pub fin: bool,
}
