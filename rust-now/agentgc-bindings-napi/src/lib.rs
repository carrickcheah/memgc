//! AgentGC FFI bindings for Node.js / Bun via napi-rs.
//!
//! Mirrors the uniffi Python surface in `agentgc-bindings/`. The two
//! binding crates intentionally coexist: uniffi → Python wheel,
//! napi-rs → npm package. They share `agentgc-core` but neither
//! shares Row types with the other.
//!
//! Concrete-type binding: `SqliteStorage` + `AzureOpenAIClient`.
//! Other backends will land as separate constructor variants.
//!
//! Build via `bun run build:debug` (debug) or `bun run build` (release).
//! Tests via `bun test`.

#![deny(clippy::all)]

use agentgc_core::llm::AzureOpenAIClient;
use agentgc_core::memory::Memory;
use agentgc_core::schema::{ActiveTask, AgentState, Artifact, ContextEntry, TaskStatus};
use agentgc_core::storage::SqliteStorage;
use agentgc_core::{AgentError as CoreAgentError, AgentGC as CoreAgentGC};
use napi::bindgen_prelude::*;
use napi_derive::napi;

// ─── Error envelope ────────────────────────────────────────────────────────

/// JS-side error code. Matches Python's `AgentGCError` six-variant shape so
/// users moving between SDKs see identical semantics.
#[napi(string_enum)]
pub enum AgentGCErrorCode {
    Init,
    Governor,
    Extract,
    Retrieve,
    Consolidate,
    Storage,
}

fn napi_err(code: AgentGCErrorCode, msg: impl Into<String>) -> Error {
    // napi-rs maps a Rust `Error` to a JS `Error`. We prefix the message
    // with `[CODE]` so callers can do `err.message.includes('[INIT]')`
    // without needing to import an enum across the FFI boundary. Future
    // upgrade path: a custom `AgentGCError` JS class with a typed `code`
    // field, once napi-rs stabilizes that.
    Error::new(
        Status::GenericFailure,
        format!("[{}] {}", code_label(code), msg.into()),
    )
}

fn code_label(code: AgentGCErrorCode) -> &'static str {
    match code {
        AgentGCErrorCode::Init => "INIT",
        AgentGCErrorCode::Governor => "GOVERNOR",
        AgentGCErrorCode::Extract => "EXTRACT",
        AgentGCErrorCode::Retrieve => "RETRIEVE",
        AgentGCErrorCode::Consolidate => "CONSOLIDATE",
        AgentGCErrorCode::Storage => "STORAGE",
    }
}

fn map_core_error(err: CoreAgentError) -> Error {
    let code = match &err {
        CoreAgentError::Governor(_) => AgentGCErrorCode::Governor,
        CoreAgentError::Extract(_) => AgentGCErrorCode::Extract,
        CoreAgentError::Retrieve(_) => AgentGCErrorCode::Retrieve,
        CoreAgentError::Consolidate(_) => AgentGCErrorCode::Consolidate,
        CoreAgentError::Storage(_) => AgentGCErrorCode::Storage,
    };
    napi_err(code, err.to_string())
}

// ─── FFI row types ─────────────────────────────────────────────────────────

/// FFI-friendly memory row. Strings instead of Uuid/DateTime so the
/// JS layer doesn't depend on those representations.
#[napi(object)]
pub struct MemoryRow {
    pub id: String,
    pub scope: String,
    pub content: String,
    pub importance: f64,
    pub tags: Vec<String>,
    pub created_at_iso: String,
}

impl From<Memory> for MemoryRow {
    fn from(m: Memory) -> Self {
        Self {
            id: m.id.to_string(),
            scope: m.scope,
            content: m.content,
            importance: m.importance,
            tags: m.tags,
            created_at_iso: m.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
pub struct ArtifactRow {
    pub file: String,
    pub description: String,
}

impl From<Artifact> for ArtifactRow {
    fn from(a: Artifact) -> Self {
        Self {
            file: a.file,
            description: a.description,
        }
    }
}

#[napi(object)]
pub struct ActiveTaskRow {
    pub intent: String,
    /// Snake-case string matching the `TaskStatus` enum
    /// (`awaiting_user_input`, `in_progress`, `complete`, `failed`).
    pub status: String,
    pub current_artifacts: Vec<ArtifactRow>,
}

impl From<ActiveTask> for ActiveTaskRow {
    fn from(t: ActiveTask) -> Self {
        Self {
            intent: t.intent,
            status: match t.status {
                TaskStatus::AwaitingUserInput => "awaiting_user_input",
                TaskStatus::InProgress => "in_progress",
                TaskStatus::Complete => "complete",
                TaskStatus::Failed => "failed",
            }
            .to_string(),
            current_artifacts: t.current_artifacts.into_iter().map(Into::into).collect(),
        }
    }
}

#[napi(object)]
pub struct ContextEntryRow {
    pub summary: String,
    pub relevance: u8,
}

impl From<ContextEntry> for ContextEntryRow {
    fn from(e: ContextEntry) -> Self {
        Self {
            summary: e.summary,
            relevance: e.relevance.get(),
        }
    }
}

#[napi(object)]
pub struct AgentStateRow {
    pub id: String,
    pub last_gc_timestamp_iso: String,
    pub learned_rules: Vec<String>,
    pub active_task: Option<ActiveTaskRow>,
    pub context_history: Vec<ContextEntryRow>,
}

impl From<AgentState> for AgentStateRow {
    fn from(s: AgentState) -> Self {
        Self {
            id: s.id,
            last_gc_timestamp_iso: s.last_gc_timestamp.to_rfc3339(),
            learned_rules: s.learned_rules,
            active_task: s.active_task.map(Into::into),
            context_history: s.context_history.into_iter().map(Into::into).collect(),
        }
    }
}

// ─── Constructor options ───────────────────────────────────────────────────

/// Constructor argument bag. Single object instead of positional args
/// keeps the JS call site readable as the parameter list grows.
#[napi(object)]
pub struct OpenOptions {
    pub sqlite_url: String,
    pub azure_endpoint: String,
    pub azure_api_key: String,
    pub azure_deployment: String,
    pub azure_api_version: String,
    pub model: String,
}

// ─── Main class ────────────────────────────────────────────────────────────

/// Public Node-facing AgentGC handle.
///
/// ```typescript
/// import { AgentGC } from 'agentgc';
///
/// const gc = await AgentGC.open({
///   sqliteUrl: 'sqlite://./agentgc.db',
///   azureEndpoint: process.env.AZURE_OPENAI_ENDPOINT!,
///   azureApiKey: process.env.AZURE_OPENAI_API_KEY!,
///   azureDeployment: 'gpt-4o-mini',
///   azureApiVersion: '2024-08-01-preview',
///   model: 'gpt-4o-mini',
/// });
///
/// const memory = await gc.extract('user-123', 'I prefer dark mode.');
/// ```
#[napi(js_name = "AgentGC")]
pub struct AgentGC {
    inner: CoreAgentGC<SqliteStorage, AzureOpenAIClient>,
}

#[napi]
impl AgentGC {
    /// Open the SQLite database (running migrations on first use), build
    /// the Azure OpenAI client, and return a ready handle.
    #[napi(factory)]
    pub async fn open(opts: OpenOptions) -> Result<Self> {
        let storage = SqliteStorage::open(&opts.sqlite_url)
            .await
            .map_err(|e| napi_err(AgentGCErrorCode::Init, format!("sqlite open: {e}")))?;
        let llm = AzureOpenAIClient::new(
            opts.azure_api_key,
            opts.azure_endpoint,
            opts.azure_deployment,
            opts.azure_api_version,
        );
        Ok(Self {
            inner: CoreAgentGC::new(storage, llm, opts.model),
        })
    }

    /// Distill one message → optional Memory row. Returns `null` on SKIP.
    #[napi]
    pub async fn extract(&self, scope: String, message: String) -> Result<Option<MemoryRow>> {
        Ok(self
            .inner
            .extract(&scope, &message)
            .await
            .map_err(map_core_error)?
            .map(MemoryRow::from))
    }

    /// Find up to `limit` memories matching `query_text` in `scope`.
    #[napi]
    pub async fn retrieve(
        &self,
        scope: String,
        query_text: String,
        limit: u32,
    ) -> Result<Vec<MemoryRow>> {
        let rows = self
            .inner
            .retrieve(&scope, &query_text, limit as usize)
            .await
            .map_err(map_core_error)?;
        Ok(rows.into_iter().map(MemoryRow::from).collect())
    }

    /// Compress noisy log → AgentState snapshot.
    #[napi]
    pub async fn consolidate(&self, agent_id: String, payload: String) -> Result<AgentStateRow> {
        let state = self
            .inner
            .consolidate(&agent_id, &payload)
            .await
            .map_err(map_core_error)?;
        Ok(state.into())
    }
}
