use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;

use crate::config::Config;

const HSTS: HeaderValue = HeaderValue::from_static("max-age=63072000; includeSubDomains");

/// Adds the security and caching headers.
pub async fn set(request: Request, next: Next) -> Response {
    let https = is_https(request.headers());
    let cache_control = match request.uri().path() {
        path if path.starts_with("/api/") => Some("max-age=0, private, must-revalidate"),
        // Revalidated on every load so that clients notice new deploys promptly.
        "/sw.js" => Some("public, max-age=0, must-revalidate"),
        _ => None,
    };

    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    if let Some(value) = cache_control {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    }
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    // Keeps other sites that open the app from sending messages to its window.
    headers.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin"));
    if https {
        headers.insert(header::STRICT_TRANSPORT_SECURITY, HSTS);
    }
    response
}

/// The public address of this server: configured, or as seen through the reverse proxy.
pub fn base_url(config: &Config, headers: &HeaderMap) -> String {
    if let Some(url) = &config.public_url {
        return url.trim_end_matches('/').to_owned();
    }
    let host = text(headers, "x-forwarded-host").or(text(headers, "host")).unwrap_or("localhost");
    let scheme = if is_https(headers) { "https" } else { "http" };
    format!("{scheme}://{host}")
}

fn is_https(headers: &HeaderMap) -> bool {
    text(headers, "x-forwarded-proto") == Some("https")
        || text(headers, "x-forwarded-ssl") == Some("on")
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}
