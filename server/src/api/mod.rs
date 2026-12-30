//! The JSON API under `/api/v1`, plus the static SPA.

mod error;
mod extract;
mod headers;
mod spa;
mod validation;
mod views;

mod auth;
mod bets;
mod invitations;
mod matches;
mod me;
mod pools;
mod push;
mod ranking;
mod users;

use axum::Router;
use axum::extract::{DefaultBodyLimit, MatchedPath, Request};
use axum::middleware::from_fn;
use axum::routing::{get, patch, post, put};
use tower_http::trace::{DefaultOnResponse, TraceLayer};
use tracing::{Level, info_span};

pub use error::{ApiError, ApiResult};

use crate::app::AppState;

/// Far more than any request needs.
const MAX_BODY: usize = 16 * 1024;

pub fn router(app: AppState) -> Router {
    Router::new()
        .route("/up", get(|| async { "OK" }))
        .nest("/api/v1", api())
        .fallback_service(spa::service(&app.config.public_dir))
        .layer(from_fn(headers::set))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(request_span)
                .on_response(DefaultOnResponse::new().level(Level::INFO))
                .on_eos(()),
        )
        .with_state(app)
}

fn api() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/me", get(me::show))
        .route("/me/settings", patch(me::update_settings))
        .route("/me/settings/stats", get(me::settings_stats))
        .route("/pools", get(pools::index).post(pools::create))
        .route("/pools/{id}", put(pools::update))
        .route("/matches", get(matches::index).post(matches::create))
        .route(
            "/matches/{id}",
            get(matches::show).put(matches::update).patch(matches::update).delete(matches::destroy),
        )
        .route("/matches/{id}/bet", put(matches::bet))
        .route("/matches/{id}/lock", put(matches::lock))
        .route("/bets", get(bets::index))
        .route("/ranking", get(ranking::show))
        .route("/ranking/history", get(ranking::history))
        .route("/ranking/virtual_players/{key}", get(ranking::virtual_player))
        .route("/users", get(users::index).post(users::create))
        .route("/users/{id}", get(users::show).delete(users::destroy))
        .route("/users/{id}/career", get(pools::career))
        .route("/users/{id}/fin", patch(users::toggle_fin))
        .route("/users/{id}/resend-invitation", post(users::resend_invitation))
        .route("/invitations/{token}", get(invitations::show))
        .route("/invitations/{token}/accept", post(invitations::accept))
        .route(
            "/push/subscriptions",
            get(push::devices).post(push::subscribe).delete(push::unsubscribe),
        )
        .route("/push/broadcast", post(push::broadcast))
        .route("/push/reminders", post(push::remind))
        .fallback(|| async { ApiError::NotFound })
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

/// Logs the route pattern rather than the path, which may contain an invitation token.
fn request_span(request: &Request) -> tracing::Span {
    let route = request.extensions().get::<MatchedPath>().map_or("static", MatchedPath::as_str);
    info_span!("request", method = %request.method(), route)
}
