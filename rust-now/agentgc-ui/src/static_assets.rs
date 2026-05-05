//! Static asset serving — bakes the React build output into the
//! Rust binary via `rust-embed` so `cargo install agentgc-ui`
//! produces a single self-contained executable.
//!
//! Until UI-D's React build runs, the embedded directory is empty.
//! In that case we serve a stub HTML page that confirms the server
//! is up and points the operator at the API endpoints.

use axum::body::Body;
use axum::http::{StatusCode, Uri, header};
use axum::response::Response;
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "static/"]
struct StaticAssets;

const STUB_HTML: &str = include_str!("../static/index.html.stub");

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    // Root or any non-asset path → React SPA's index.html (or our
    // stub when the React build hasn't been embedded yet). This is
    // the SPA-routing pattern: every URL the SPA owns falls through
    // to index.html so client-side routing can take over.
    if path.is_empty() || !path.contains('.') {
        return spa_index_response();
    }

    match StaticAssets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime.as_ref())
                .body(Body::from(content.data.into_owned()))
                .unwrap_or_else(|_| Response::new(Body::empty()))
        }
        None => spa_index_response(),
    }
}

/// Serve `index.html` if the React build is embedded, else the stub.
fn spa_index_response() -> Response {
    if let Some(index) = StaticAssets::get("index.html") {
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(index.data.into_owned()))
            .unwrap_or_else(|_| Response::new(Body::empty()))
    } else {
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(STUB_HTML))
            .unwrap_or_else(|_| Response::new(Body::empty()))
    }
}
