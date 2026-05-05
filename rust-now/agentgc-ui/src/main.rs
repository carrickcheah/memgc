//! `agentgc-ui` — local read-only web inspector for AgentGC memory state.
//!
//! Spawn ad-hoc against any SQLite or Postgres database that AgentGC
//! has populated:
//!
//! ```bash
//! cargo run -p agentgc-ui -- --storage sqlite:///tmp/agentgc.db --port 7676
//! cargo run -p agentgc-ui -- --storage postgres://... --port 7676
//! ```
//!
//! This is **the first daemon-shaped thing AgentGC ships**. The
//! library itself stays sync + stateless; this binary exists to give
//! developers a visual debugger for their memory store. Read-only by
//! design — no archive / sweep / mutation buttons. Localhost-only
//! default; SSO is enterprise tier.

mod handlers;
mod state;
mod static_assets;

use axum::Router;
use clap::Parser;
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::trace::TraceLayer;

#[derive(Debug, Parser)]
#[command(
    name = "agentgc-ui",
    about = "Read-only inspection UI for AgentGC memory state."
)]
struct Cli {
    /// Storage URL. Currently supports `sqlite://...` (file) and
    /// `sqlite::memory:` (ephemeral). Postgres URLs are accepted but
    /// require the matching column dimensions; for the v1 UI we
    /// recommend SQLite for local debugging.
    #[arg(long, default_value = "sqlite::memory:")]
    storage: String,
    /// HTTP port to bind. Default 7676 — same shape as Mem0's
    /// `tomboserve` port, picked because nothing else collides on
    /// most dev machines.
    #[arg(long, default_value_t = 7676)]
    port: u16,
    /// Bind address. Defaults to localhost; pass `0.0.0.0` to expose
    /// to LAN at your own risk.
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber_init();

    let cli = Cli::parse();
    let app_state = Arc::new(state::AppState::open(&cli.storage).await?);

    let app = Router::new()
        .merge(handlers::api_routes())
        .fallback(static_assets::serve)
        .layer(TraceLayer::new_for_http())
        .with_state(app_state);

    let addr: SocketAddr = format!("{}:{}", cli.host, cli.port).parse()?;
    eprintln!(
        "AgentGC UI listening on http://{addr} (storage: {})",
        cli.storage
    );

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

/// Lightweight tracing setup. No env-filter dep — tower-http's
/// TraceLayer emits to whatever subscriber is registered, and stderr
/// is fine for a local dev tool.
fn tracing_subscriber_init() {
    // Intentionally minimal. If we ever need finer control, swap in
    // tracing-subscriber's EnvFilter.
}

/// Wait for SIGINT (Ctrl-C) to trigger graceful shutdown.
async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    eprintln!("agentgc-ui: shutdown signal received");
}
