use std::borrow::Cow;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::{EmbeddedFile, RustEmbed};
use tower_http::services::ServeDir;

/// The built frontend. Debug builds read it from the disk.
#[derive(RustEmbed)]
#[folder = "../frontend/dist"]
#[allow_missing = true]
struct Frontend;

/// Serves the built SPA: real files as they are, and the application shell for every
/// client-side route. The files are the ones in the binary, unless a directory is given.
pub fn service(public_dir: Option<&Path>) -> Router {
    let Some(dir) = public_dir else { return embedded::<Frontend>() };
    let shell =
        Router::new().fallback_service(get(shell_on_disk).with_state(dir.join("index.html")));
    Router::new().fallback_service(
        ServeDir::new(dir).append_index_html_on_directories(false).fallback(shell),
    )
}

async fn shell_on_disk(State(index): State<PathBuf>, uri: Uri) -> Response {
    shell(&uri, tokio::fs::read(index).await.ok().map(Cow::Owned))
}

fn embedded<Files: RustEmbed + 'static>() -> Router {
    Router::new().fallback(get(async |uri: Uri, headers: HeaderMap| {
        match Files::get(uri.path().trim_start_matches('/')) {
            Some(file) => embedded_file(&uri, &headers, file),
            None => shell(&uri, Files::get("index.html").map(|file| file.data)),
        }
    }))
}

fn embedded_file(uri: &Uri, headers: &HeaderMap, file: EmbeddedFile) -> Response {
    let hash = file.metadata.sha256_hash().iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    // The names of the assets contain a hash of their content.
    let cache_control = if uri.path().starts_with("/assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let caching =
        [(header::CACHE_CONTROL, cache_control.to_owned()), (header::ETAG, format!("\"{hash}\""))];
    // A proxy that compresses the response may have changed the rest of the tag.
    let known = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|tags| tags.to_str().is_ok_and(|tags| tags.contains(&hash)));
    if known {
        return (StatusCode::NOT_MODIFIED, caching).into_response();
    }
    let content_type = [(header::CONTENT_TYPE, file.metadata.mimetype().to_owned())];
    (caching, content_type, file.data).into_response()
}

fn shell(uri: &Uri, index: Option<Cow<'static, [u8]>>) -> Response {
    // A dot marks a missing file and /api an unknown endpoint, neither an SPA route.
    if uri.path().contains('.') || uri.path().starts_with("/api") {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Always revalidated: it points at the content-hashed assets.
    let headers =
        [(header::CACHE_CONTROL, "no-cache"), (header::CONTENT_TYPE, "text/html; charset=utf-8")];
    match index {
        Some(html) => (headers, html).into_response(),
        None => (StatusCode::NOT_FOUND, "Frontend not built.").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt;

    use super::*;

    #[derive(RustEmbed)]
    #[folder = "tests/public"]
    struct Example;

    async fn request(path: &str, etag: Option<&str>) -> Response {
        let mut request = Request::builder().uri(path);
        if let Some(etag) = etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        embedded::<Example>().oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    }

    #[tokio::test]
    async fn serves_embedded_files() {
        let script = request("/assets/app.js", None).await;
        assert_eq!(script.status(), StatusCode::OK);
        assert_eq!(script.headers()["content-type"], "text/javascript");
        assert!(script.headers()["cache-control"].to_str().unwrap().contains("immutable"));
        let etag = script.headers()["etag"].to_str().unwrap();
        assert_eq!(request("/assets/app.js", Some(etag)).await.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(request("/sw.js", Some(etag)).await.status(), StatusCode::OK);
        assert_eq!(request("/sw.js", None).await.headers()["cache-control"], "no-cache");
    }

    #[tokio::test]
    async fn serves_the_embedded_shell_for_client_side_routes() {
        for path in ["/", "/matches/12", "/invitations/abc~def"] {
            let shell = request(path, None).await;
            assert_eq!(shell.status(), StatusCode::OK, "{path}");
            assert_eq!(shell.headers()["cache-control"], "no-cache");
            let html = to_bytes(shell.into_body(), usize::MAX).await.unwrap();
            assert!(String::from_utf8_lossy(&html).contains("SPA"));
        }
        for path in ["/assets/gone.js", "/api/v2", "/../Cargo.toml"] {
            assert_eq!(request(path, None).await.status(), StatusCode::NOT_FOUND, "{path}");
        }
    }
}
