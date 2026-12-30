//! Serving the SPA next to the API.

mod common;

use axum::http::{Method, StatusCode};
use common::{Response, TestApp};

async fn get(path: &str) -> Response {
    TestApp::new().request(Method::GET, path, None, None).await
}

#[tokio::test]
async fn serves_the_shell_for_client_side_routes() {
    for path in ["/", "/matches/12", "/invitations/abc~def"] {
        let response = get(path).await;
        assert_eq!(response.status, StatusCode::OK, "{path}");
        assert!(response.json.as_str().unwrap().contains("SPA"));
        assert_eq!(response.headers["cache-control"], "no-cache");
        assert_eq!(response.headers["x-frame-options"], "SAMEORIGIN");
    }
}

#[tokio::test]
async fn serves_files_and_reports_missing_ones() {
    let script = get("/assets/app.js").await;
    assert_eq!(script.status, StatusCode::OK);
    assert_eq!(script.headers["content-type"], "text/javascript");
    let worker = get("/sw.js").await;
    assert_eq!(worker.headers["cache-control"], "public, max-age=0, must-revalidate");
    for path in ["/assets/gone.js", "/api/v1/nope", "/api/v2"] {
        assert_eq!(get(path).await.status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn reports_health() {
    let app = TestApp::new();
    let status = async || app.request(Method::GET, "/up", None, None).await.status;
    assert_eq!(status().await, StatusCode::OK);
    app.state.db.lock().execute_batch("ALTER TABLE tournaments RENAME TO gone").unwrap();
    assert_eq!(status().await, StatusCode::SERVICE_UNAVAILABLE);
}
