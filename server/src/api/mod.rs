//! The JSON API under `/api/v1`, plus the static SPA. Handlers only translate between HTTP
//! and the layers below.

mod error;
mod extract;
mod headers;
mod spa;
mod validation;

mod auth;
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
use axum::routing::get;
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
        .merge(auth::routes())
        .merge(invitations::routes())
        .merge(matches::routes())
        .merge(me::routes())
        .merge(pools::routes())
        .merge(push::routes())
        .merge(ranking::routes())
        .merge(users::routes())
        .fallback(|| async { ApiError::NotFound })
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

/// Logs the route pattern rather than the path, which may contain an invitation token.
fn request_span(request: &Request) -> tracing::Span {
    let route = request.extensions().get::<MatchedPath>().map_or("static", MatchedPath::as_str);
    info_span!("request", method = %request.method(), route)
}
