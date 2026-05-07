//! AgentGC FFI bindings — Python (via uniffi) and future TypeScript surface.
//!
//! Concrete-type binding: `SqliteStorage` + `AzureOpenAIClient`. Other
//! storage/LLM combinations live in separate binding crates or future
//! constructor variants. This avoids the AFIT/dyn-trait incompatibility
//! that would otherwise force runtime polymorphism through every call —
//! uniffi works best with concrete types.
//!
//! Build the Python wheel with `maturin build --release` from this
//! crate's directory. See README.md for the full toolchain.

use agentgc::llm::AzureOpenAIClient;
use agentgc::llm::embedder::AzureOpenAIEmbedder;
use agentgc::memory::Memory;
use agentgc::retrieve::{
    retrieve_hybrid as core_retrieve_hybrid,
    retrieve_hybrid_expanded as core_retrieve_hybrid_expanded, RetrieveConfig,
};
use agentgc::schema::{ActiveTask, AgentState, Artifact, ContextEntry, TaskStatus};
use agentgc::storage::SqliteStorage;
use agentgc::{AgentError as CoreAgentError, AgentGC as CoreAgentGC};
use chrono::DateTime;

/// FFI-friendly error envelope. Variants intentionally flat — Python
/// users get a clean `try/except AgentGCError.GOVERNOR` shape.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    /// Construction-time failure (e.g. SQLite open, migration error).
    /// Distinct from extract/retrieve/consolidate so Python catches
    /// `AgentGCError.INIT` for "could not start" vs `AgentGCError.EXTRACT`
    /// for "operation failed."
    #[error("init: {0}")]
    Init(String),

    #[error("governor: {0}")]
    Governor(String),

    #[error("extract: {0}")]
    Extract(String),

    #[error("retrieve: {0}")]
    Retrieve(String),

    #[error("consolidate: {0}")]
    Consolidate(String),

    #[error("storage: {0}")]
    Storage(String),
}

impl From<CoreAgentError> for AgentError {
    fn from(err: CoreAgentError) -> Self {
        match &err {
            CoreAgentError::Governor(_) => AgentError::Governor(err.to_string()),
            CoreAgentError::Extract(_) => AgentError::Extract(err.to_string()),
            CoreAgentError::Retrieve(_) => AgentError::Retrieve(err.to_string()),
            CoreAgentError::Consolidate(_) => AgentError::Consolidate(err.to_string()),
            CoreAgentError::Storage(_) => AgentError::Storage(err.to_string()),
        }
    }
}

/// FFI-friendly memory row (no Uuid/DateTime types — strings instead).
///
/// `session_date_iso` is the structured timestamp of the in-world
/// event the memory describes, populated by
/// [`AgentGC::extract_with_session_date`]. Distinct from
/// `created_at_iso` (which records when extract ran). `None` on rows
/// that pre-date Phase 3 or were stored via the session-date-less
/// `extract` path.
///
/// `score` carries the final fused recall score for rows surfaced via
/// `retrieve_hybrid` — same scalar that drove the rank order. `None`
/// for the lexical-only `retrieve` path because RRF is not run there.
#[derive(Debug, Clone)]
pub struct MemoryRow {
    pub id: String,
    pub scope: String,
    pub content: String,
    pub importance: f64,
    pub tags: Vec<String>,
    pub created_at_iso: String,
    pub session_date_iso: Option<String>,
    pub score: Option<f64>,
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
            session_date_iso: m.session_date.map(|d| d.to_rfc3339()),
            score: None,
        }
    }
}

impl MemoryRow {
    /// Build a row with the score field populated. Used by
    /// `retrieve_hybrid` to surface real fused scores instead of the
    /// `None` placeholder the bare `From<Memory>` impl produces.
    fn with_score(memory: Memory, score: f64) -> Self {
        let mut row = Self::from(memory);
        row.score = Some(score);
        row
    }
}

#[derive(Debug, Clone)]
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

#[derive(Debug, Clone)]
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

#[derive(Debug, Clone)]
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

/// FFI-friendly snapshot. Mirrors `AgentState` but uses string timestamps
/// and primitives instead of chrono / `TaskStatus` / `Relevance` types.
#[derive(Debug, Clone)]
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

/// Public Python-facing AgentGC handle.
///
/// Constructed via the async `open()` or `open_with_embedder()` factory.
/// Python's `__init__` cannot be async — uniffi maps async alternate
/// constructors to `await AgentGC.open(...)` on the Python side.
///
/// The `embedder` field stays None when the handle is opened via the
/// embedder-less `open()`. `retrieve_hybrid` falls back to plain lexical
/// retrieve in that case so callers don't have to branch.
pub struct AgentGC {
    inner: CoreAgentGC<SqliteStorage, AzureOpenAIClient>,
    embedder: Option<AzureOpenAIEmbedder>,
}

// Every async method body is wrapped in `async_compat::Compat::new(...)`
// so the inner sqlx/reqwest calls have a Tokio reactor available — uniffi
// 0.29's UDL async dispatch doesn't establish one. Without this wrap,
// the first sqlx call panics with "this functionality requires a Tokio
// context" (discovered via dogfood, run 2026-05-06; fixed in v0.0.5).
impl AgentGC {
    /// Open the SQLite database (running migrations on first use), build
    /// the Azure OpenAI client, and return a ready handle. No embedder —
    /// hybrid retrieve falls back to lexical-only ranking.
    pub async fn open(
        sqlite_url: String,
        azure_endpoint: String,
        azure_api_key: String,
        azure_deployment: String,
        azure_api_version: String,
        model: String,
    ) -> Result<Self, AgentError> {
        async_compat::Compat::new(async move {
            let storage = SqliteStorage::open(&sqlite_url)
                .await
                .map_err(|e| AgentError::Init(format!("sqlite open: {e}")))?;
            let llm = AzureOpenAIClient::new(
                azure_api_key,
                azure_endpoint,
                azure_deployment,
                azure_api_version,
            );
            Ok(Self {
                inner: CoreAgentGC::new(storage, llm, model),
                embedder: None,
            })
        })
        .await
    }

    /// Open with both Azure OpenAI chat (for extract/consolidate) AND
    /// Azure OpenAI embeddings (for `retrieve_hybrid`'s vector channel).
    /// Embedder dimensions must match the deployment's output (3072 for
    /// `text-embedding-3-large`, 1536 for `text-embedding-3-small`).
    pub async fn open_with_embedder(
        sqlite_url: String,
        azure_endpoint: String,
        azure_api_key: String,
        azure_deployment: String,
        azure_api_version: String,
        model: String,
        embedder_endpoint: String,
        embedder_api_key: String,
        embedder_deployment: String,
        embedder_api_version: String,
        embedder_dimensions: u32,
    ) -> Result<Self, AgentError> {
        async_compat::Compat::new(async move {
            let storage = SqliteStorage::open(&sqlite_url)
                .await
                .map_err(|e| AgentError::Init(format!("sqlite open: {e}")))?;
            let llm = AzureOpenAIClient::new(
                azure_api_key,
                azure_endpoint,
                azure_deployment,
                azure_api_version,
            );
            let embedder = AzureOpenAIEmbedder::new(
                embedder_api_key,
                embedder_endpoint,
                embedder_deployment,
                embedder_api_version,
                embedder_dimensions as usize,
            );
            Ok(Self {
                inner: CoreAgentGC::new(storage, llm, model),
                embedder: Some(embedder),
            })
        })
        .await
    }

    pub async fn extract(
        &self,
        scope: String,
        message: String,
    ) -> Result<Option<MemoryRow>, AgentError> {
        async_compat::Compat::new(async move {
            Ok(self
                .inner
                .extract(&scope, &message)
                .await?
                .map(MemoryRow::from))
        })
        .await
    }

    /// Extract one durable fact and stamp it with the in-world event
    /// time the message describes (Unix epoch seconds).
    ///
    /// `session_timestamp_secs` is interpreted as a UTC Unix timestamp.
    /// Non-positive values (`<= 0`) and out-of-range values are treated
    /// as "no timestamp" — the row's `session_date` stays `None` and
    /// behavior matches the legacy [`AgentGC::extract`] surface. This
    /// makes a default-constructed `0` from a Python caller mean "I
    /// didn't actually have a timestamp" rather than "1970-01-01."
    ///
    /// Storing the timestamp as **metadata** (rather than baking the
    /// date into the content text) is the Mem0-pattern fix for
    /// LoCoMo conv 1: embeddings stay clean, retrieval surfaces the
    /// real content, and the caller decides at answer-time whether
    /// to surface the date.
    pub async fn extract_with_session_date(
        &self,
        scope: String,
        message: String,
        session_timestamp_secs: i64,
    ) -> Result<Option<MemoryRow>, AgentError> {
        async_compat::Compat::new(async move {
            // Treat 0 / negative as "absent" — Python's None / default-
            // constructed int both arrive here as 0, and an accidental
            // 1970 stamp would be worse than no stamp at all.
            let session_at = if session_timestamp_secs > 0 {
                DateTime::from_timestamp(session_timestamp_secs, 0)
            } else {
                None
            };
            Ok(self
                .inner
                .extract_with_session_date(&scope, &message, session_at)
                .await?
                .map(MemoryRow::from))
        })
        .await
    }

    pub async fn retrieve(
        &self,
        scope: String,
        query_text: String,
        limit: u32,
    ) -> Result<Vec<MemoryRow>, AgentError> {
        async_compat::Compat::new(async move {
            let rows = self
                .inner
                .retrieve(&scope, &query_text, limit as usize)
                .await?;
            Ok(rows.into_iter().map(MemoryRow::from).collect())
        })
        .await
    }

    /// Hybrid retrieve: vector cosine + BM25, ID-merged. Requires the
    /// handle to have been opened via `open_with_embedder`. Without an
    /// embedder, falls back to plain lexical `retrieve` so callers
    /// don't have to branch.
    ///
    /// Each surfaced row carries its real fused recall score in the
    /// `score` field. Lexical-only fallback rows have `score = None`
    /// because the RRF + cosine blend doesn't run there; the order is
    /// what the lexical channel produced.
    pub async fn retrieve_hybrid(
        &self,
        scope: String,
        query_text: String,
        limit: u32,
    ) -> Result<Vec<MemoryRow>, AgentError> {
        async_compat::Compat::new(async move {
            let Some(embedder) = self.embedder.as_ref() else {
                // No embedder — fall back to lexical-only retrieve so
                // benchmark code can call retrieve_hybrid uniformly.
                let rows = self
                    .inner
                    .retrieve(&scope, &query_text, limit as usize)
                    .await?;
                return Ok(rows.into_iter().map(MemoryRow::from).collect());
            };
            let config = RetrieveConfig {
                limit: limit as usize,
                ..RetrieveConfig::default()
            };
            let rows = core_retrieve_hybrid(
                self.inner.storage(),
                embedder,
                &scope,
                &query_text,
                &config,
            )
            .await
            .map_err(|e| AgentError::Retrieve(format!("hybrid: {e}")))?;
            Ok(rows
                .into_iter()
                .map(|(m, score)| MemoryRow::with_score(m, score))
                .collect())
        })
        .await
    }

    /// Multi-query hybrid retrieve (Phase 4 / Fix #5: CoT expansion).
    ///
    /// LLM rewrites the user query into 2-3 angles, runs `retrieve_hybrid`
    /// against each concurrently, then fuses the per-query result lists
    /// via N-list RRF. Use when recall matters more than latency — adds
    /// one expansion round-trip plus N-1 extra hybrid retrievals per call.
    ///
    /// Falls back to plain lexical `retrieve` when the handle was opened
    /// without an embedder (mirrors `retrieve_hybrid` so adapters can
    /// branch on a single `open_with_embedder` flag).
    pub async fn retrieve_hybrid_expanded(
        &self,
        scope: String,
        query_text: String,
        limit: u32,
    ) -> Result<Vec<MemoryRow>, AgentError> {
        async_compat::Compat::new(async move {
            let Some(embedder) = self.embedder.as_ref() else {
                // No embedder — fall back to lexical-only retrieve so
                // benchmark code can call retrieve_hybrid_expanded
                // uniformly without an `if embedder is None` branch.
                let rows = self
                    .inner
                    .retrieve(&scope, &query_text, limit as usize)
                    .await?;
                return Ok(rows.into_iter().map(MemoryRow::from).collect());
            };
            let config = RetrieveConfig {
                limit: limit as usize,
                ..RetrieveConfig::default()
            };
            let rows = core_retrieve_hybrid_expanded(
                self.inner.storage(),
                embedder,
                self.inner.llm(),
                self.inner.model(),
                &scope,
                &query_text,
                &config,
            )
            .await
            .map_err(|e| AgentError::Retrieve(format!("hybrid_expanded: {e}")))?;
            Ok(rows.into_iter().map(MemoryRow::from).collect())
        })
        .await
    }

    pub async fn consolidate(
        &self,
        agent_id: String,
        payload: String,
    ) -> Result<AgentStateRow, AgentError> {
        async_compat::Compat::new(async move {
            let state = self.inner.consolidate(&agent_id, &payload).await?;
            Ok(state.into())
        })
        .await
    }
}

uniffi::include_scaffolding!("agentgc");
