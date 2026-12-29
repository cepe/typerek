use std::path::{Path, PathBuf};

use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use tower_http::services::ServeDir;

/// Serves the built SPA: real files as they are, and the application shell for every
/// client-side route.
pub fn service(public_dir: &Path) -> ServeDir<Router> {
    let shell =
        Router::new().fallback_service(get(shell).with_state(public_dir.join("index.html")));
    ServeDir::new(public_dir).append_index_html_on_directories(false).fallback(shell)
}

async fn shell(State(index): State<PathBuf>, uri: Uri) -> Response {
    // A dot marks a missing file and /api an unknown endpoint, neither an SPA route.
    if uri.path().contains('.') || uri.path().starts_with("/api") {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read_to_string(index).await {
        // Always revalidated: it points at the content-hashed assets.
        Ok(html) => ([(header::CACHE_CONTROL, "no-cache")], Html(html)).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "Frontend not built.").into_response(),
    }
}
