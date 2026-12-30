use axum::Router;
use axum::extract::State;
use axum::routing::{get, patch};
use serde::{Deserialize, Serialize};

use super::ApiResult;
use super::extract::{CurrentUser, Json};
use crate::app::{App, AppState};
use crate::domain::{Settings, Theme, User};
use crate::services::accounts;
use crate::store::users;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/me", get(show))
        .route("/me/settings", patch(update_settings))
        .route("/me/settings/stats", get(settings_stats))
}

/// The signed-in user with the app-level constants the SPA reads once at sign-in.
#[derive(Serialize)]
pub struct CurrentUserView {
    id: i64,
    username: String,
    admin: bool,
    discord_url: Option<String>,
    /// For subscribing to push notifications; `null` when they are disabled.
    vapid_public_key: Option<String>,
    settings: Settings,
}

impl CurrentUserView {
    pub fn new(app: &App, user: User) -> Self {
        Self {
            id: user.id,
            username: user.username,
            admin: user.admin,
            discord_url: app.config.discord_url.clone(),
            vapid_public_key: app.vapid_public_key.clone(),
            settings: user.settings,
        }
    }
}

async fn show(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> ApiResult<Json<CurrentUserView>> {
    Ok(Json(CurrentUserView::new(&app, user)))
}

#[derive(Deserialize)]
pub struct SettingsRequest {
    settings: SettingsPatch,
}

/// The preferences to change; the rest keep their values.
#[derive(Deserialize)]
struct SettingsPatch {
    drzewko_mode: Option<bool>,
    bet_lock: Option<bool>,
    push_results: Option<bool>,
    push_reminders: Option<bool>,
    theme: Option<String>,
    favorite_user_ids: Option<Vec<i64>>,
    match_order_by_ranking: Option<bool>,
    virtual_players: Option<bool>,
    seed_strategy: Option<bool>,
    rule_strategy: Option<bool>,
}

impl SettingsPatch {
    fn apply_to(self, settings: &mut Settings, user_id: i64) {
        let flags = [
            (&mut settings.drzewko_mode, self.drzewko_mode),
            (&mut settings.bet_lock, self.bet_lock),
            (&mut settings.push_results, self.push_results),
            (&mut settings.push_reminders, self.push_reminders),
            (&mut settings.match_order_by_ranking, self.match_order_by_ranking),
            (&mut settings.virtual_players, self.virtual_players),
            (&mut settings.seed_strategy, self.seed_strategy),
            (&mut settings.rule_strategy, self.rule_strategy),
        ];
        for (setting, change) in flags {
            *setting = change.unwrap_or(*setting);
        }
        // An unknown theme is ignored rather than rejected.
        if let Some(theme) = self.theme.and_then(|theme| theme.parse().ok()) {
            settings.theme = theme;
        }
        if let Some(ids) = self.favorite_user_ids {
            settings.favorite_user_ids = favorites(ids, user_id);
        }
    }
}

/// Drops duplicates, invalid ids and the user themselves.
fn favorites(ids: Vec<i64>, user_id: i64) -> Vec<i64> {
    let mut favorites = Vec::with_capacity(ids.len());
    for id in ids {
        if id > 0 && id != user_id && !favorites.contains(&id) {
            favorites.push(id);
        }
    }
    favorites
}

#[derive(Serialize)]
pub struct SettingsResponse {
    settings: Settings,
}

async fn update_settings(
    State(app): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(request): Json<SettingsRequest>,
) -> ApiResult<Json<SettingsResponse>> {
    let settings = accounts::update_settings(&mut app.db.lock(), user.id, |settings| {
        request.settings.apply_to(settings, user.id);
    })?;
    Ok(Json(SettingsResponse { settings }))
}

/// How many users have each preference switched on. The push sub-toggles are left out:
/// they default to on, so their counts would mean nothing.
#[derive(Default, Serialize)]
pub struct SettingsStats {
    drzewko_mode: usize,
    bet_lock: usize,
    push_enabled: usize,
    match_order_by_ranking: usize,
    virtual_players: usize,
    seed_strategy: usize,
    rule_strategy: usize,
    /// Users who turned dark mode on at all, always or at night.
    theme: usize,
}

async fn settings_stats(
    State(app): State<AppState>,
    _: CurrentUser,
) -> ApiResult<Json<SettingsStats>> {
    let users = users::all(&app.db.lock())?;
    let count = |enabled: fn(&Settings) -> bool| {
        users.iter().filter(|user| enabled(&user.settings)).count()
    };
    Ok(Json(SettingsStats {
        drzewko_mode: count(|s| s.drzewko_mode),
        bet_lock: count(|s| s.bet_lock),
        push_enabled: count(|s| s.push_enabled),
        match_order_by_ranking: count(|s| s.match_order_by_ranking),
        virtual_players: count(|s| s.virtual_players),
        seed_strategy: count(|s| s.seed_strategy),
        rule_strategy: count(|s| s.rule_strategy),
        theme: count(|s| s.theme != Theme::Light),
    }))
}
