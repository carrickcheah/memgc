//! API handlers — five read-only endpoints that the React SPA consumes.
//!
//! Routes:
//! - `GET /api/scopes` — distinct scopes in storage
//! - `GET /api/scopes/:scope/memories` — list memories in scope
//! - `GET /api/memories/:id` — one memory + its score breakdown
//! - `GET /api/lineage/:lineage_id` — version chain
//! - `GET /api/sweep/preview` — dry_sweep for current config
//! - `GET /api/audit` — empty for now (audit is on AgentGC handle, not Storage)

use crate::state::AppState;
use agentgc::memory::{Memory, Query, ScoreWeights};
use agentgc::storage::{DrySweepRow, SweepAction, SweepConfig, SweepStats};
use agentgc::{MemoryStatus, ScoreBreakdown};
use axum::Router;
use axum::extract::{Path, Query as QueryExt, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use chrono::Duration;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

pub fn api_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/scopes", get(list_scopes))
        .route("/api/scopes/{scope}/memories", get(list_scope_memories))
        .route("/api/memories/{id}", get(get_memory))
        .route("/api/lineage/{lineage_id}", get(get_lineage))
        .route("/api/sweep/preview", get(sweep_preview))
        .route("/api/audit", get(get_audit))
        .route("/api/health", get(get_health))
}

// ---------------- /api/health ----------------

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    started_at_iso: String,
}

async fn get_health(State(s): State<Arc<AppState>>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        started_at_iso: s.started_at.to_rfc3339(),
    })
}

// ---------------- /api/scopes ----------------

async fn list_scopes(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    match s.storage.distinct_scopes().await {
        Ok(scopes) => Json(scopes).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ---------------- /api/scopes/:scope/memories ----------------

#[derive(Deserialize)]
struct ListMemoriesQuery {
    #[serde(default)]
    status: Option<String>,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    text: Option<String>,
}

fn default_limit() -> usize {
    50
}

#[derive(Serialize)]
struct MemorySummary {
    id: String,
    scope: String,
    content: String,
    importance: f64,
    tags: Vec<String>,
    created_at_iso: String,
    last_accessed_iso: Option<String>,
    status: String,
    version: u32,
    lineage_id: String,
    recall_count: u32,
}

impl From<Memory> for MemorySummary {
    fn from(m: Memory) -> Self {
        Self {
            id: m.id.to_string(),
            scope: m.scope,
            content: m.content,
            importance: m.importance,
            tags: m.tags,
            created_at_iso: m.created_at.to_rfc3339(),
            last_accessed_iso: m.last_accessed.map(|t| t.to_rfc3339()),
            status: m.status.as_str().to_string(),
            version: m.version,
            lineage_id: m.lineage_id.to_string(),
            recall_count: m.recall_count,
        }
    }
}

async fn list_scope_memories(
    State(s): State<Arc<AppState>>,
    Path(scope): Path<String>,
    QueryExt(q): QueryExt<ListMemoriesQuery>,
) -> impl IntoResponse {
    let include_archived = matches!(q.status.as_deref(), Some("archived") | Some("all"));
    let query = Query {
        scope,
        limit: q.limit,
        offset: q.offset,
        tags: Vec::new(),
        text: q.text,
        vector: None,
        include_archived,
        // Phase 3 — UI does not yet expose date-range filter knobs.
        // Defaults preserve the prior pre-filter behavior.
        session_date_after: None,
        session_date_before: None,
    };
    match s.storage.query(&query).await {
        Ok(rows) => {
            let summaries: Vec<MemorySummary> = rows.into_iter().map(MemorySummary::from).collect();
            Json(summaries).into_response()
        }
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ---------------- /api/memories/:id ----------------

#[derive(Serialize)]
struct MemoryDetail {
    #[serde(flatten)]
    summary: MemorySummary,
    metadata: serde_json::Value,
    query_hashes: Vec<String>,
    recall_days: Vec<chrono::NaiveDate>,
    content_hash: String,
    score: f64,
    score_breakdown: ScoreBreakdown,
    has_embedding: bool,
}

async fn get_memory(State(s): State<Arc<AppState>>, Path(id): Path<String>) -> impl IntoResponse {
    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return json_err(StatusCode::BAD_REQUEST, "invalid uuid").into_response(),
    };
    match s.storage.fetch_by_id(id).await {
        Ok(Some(m)) => {
            let now = chrono::Utc::now();
            let weights = ScoreWeights::default();
            let breakdown = m.score_breakdown(now, &weights, Duration::days(14), None);
            let score = breakdown.weighted_total(&weights);
            let has_embedding = m.embedding.is_some();
            let detail = MemoryDetail {
                summary: MemorySummary::from(m.clone()),
                metadata: m.metadata,
                query_hashes: m.query_hashes,
                recall_days: m.recall_days,
                content_hash: m.content_hash,
                score,
                score_breakdown: breakdown,
                has_embedding,
            };
            Json(detail).into_response()
        }
        Ok(None) => json_err(StatusCode::NOT_FOUND, "memory not found").into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ---------------- /api/lineage/:lineage_id ----------------

async fn get_lineage(
    State(s): State<Arc<AppState>>,
    Path(lineage_id): Path<String>,
) -> impl IntoResponse {
    let lineage_id = match Uuid::parse_str(&lineage_id) {
        Ok(u) => u,
        Err(_) => return json_err(StatusCode::BAD_REQUEST, "invalid uuid").into_response(),
    };
    match s.storage.history(lineage_id).await {
        Ok(rows) => {
            let summaries: Vec<MemorySummary> = rows.into_iter().map(MemorySummary::from).collect();
            Json(summaries).into_response()
        }
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ---------------- /api/sweep/preview ----------------

#[derive(Serialize)]
struct SweepPreviewRow {
    memory: MemorySummary,
    score: f64,
    breakdown: ScoreBreakdown,
    action: &'static str,
}

#[derive(Serialize)]
struct SweepPreviewResponse {
    config: SweepPreviewConfig,
    summary: SweepPreviewSummary,
    rows: Vec<SweepPreviewRow>,
}

#[derive(Serialize)]
struct SweepPreviewConfig {
    survival_threshold: f64,
    half_life_days: i64,
    enforce_ttl: bool,
}

#[derive(Serialize, Default)]
struct SweepPreviewSummary {
    scanned: u64,
    keep_active: u64,
    collect: u64,
    expire: u64,
}

async fn sweep_preview(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    let cfg = SweepConfig::default();
    match s.storage.dry_sweep(&cfg).await {
        Ok(rows) => {
            let mut summary = SweepPreviewSummary::default();
            let preview_rows: Vec<SweepPreviewRow> = rows
                .into_iter()
                .map(|r: DrySweepRow| {
                    summary.scanned += 1;
                    let action_str = match r.action {
                        SweepAction::KeepActive => {
                            summary.keep_active += 1;
                            "keep_active"
                        }
                        SweepAction::Collect => {
                            summary.collect += 1;
                            "collect"
                        }
                        SweepAction::Expire => {
                            summary.expire += 1;
                            "expire"
                        }
                    };
                    SweepPreviewRow {
                        memory: MemorySummary::from(r.memory),
                        score: r.score,
                        breakdown: r.component_breakdown,
                        action: action_str,
                    }
                })
                .collect();
            Json(SweepPreviewResponse {
                config: SweepPreviewConfig {
                    survival_threshold: cfg.survival_threshold,
                    half_life_days: cfg.half_life.num_days(),
                    enforce_ttl: cfg.enforce_ttl,
                },
                summary,
                rows: preview_rows,
            })
            .into_response()
        }
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()).into_response(),
    }
}

// ---------------- /api/audit ----------------

#[derive(Serialize)]
struct AuditResponse {
    note: &'static str,
    entries: Vec<()>,
}

async fn get_audit(State(_s): State<Arc<AppState>>) -> impl IntoResponse {
    // The audit log lives on the `AgentGC` handle, not on `Storage`.
    // The UI binary inspects a database directly, so it doesn't have
    // an `AgentGC` instance to pull from. We return an empty list
    // with a documentation pointer; UI-D's "Recent activity" view
    // disables itself when this list is empty. A future revision can
    // wire the audit log through a separate IPC channel (e.g. the UI
    // tails a JSONL file the host process writes).
    Json(AuditResponse {
        note: "Audit log is on the AgentGC handle, not the storage backend. \
               Wire this UI to your AgentGC instance to populate this endpoint.",
        entries: Vec::new(),
    })
}

// ---------------- helpers ----------------

#[derive(Serialize)]
struct ErrPayload<'a> {
    error: &'a str,
}

fn json_err(code: StatusCode, msg: &str) -> impl IntoResponse + '_ {
    (code, Json(ErrPayload { error: msg }))
}

#[allow(dead_code)]
fn _unused() {
    let _ = std::any::TypeId::of::<MemoryStatus>();
    let _ = std::any::TypeId::of::<SweepStats>();
}
