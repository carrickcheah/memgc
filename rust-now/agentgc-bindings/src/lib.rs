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

use agentgc_core::llm::AzureOpenAIClient;
use agentgc_core::memory::Memory;
use agentgc_core::schema::{ActiveTask, AgentState, Artifact, ContextEntry, TaskStatus};
use agentgc_core::storage::SqliteStorage;
use agentgc_core::{AgentError as CoreAgentError, AgentGC as CoreAgentGC};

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
#[derive(Debug, Clone)]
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
/// Constructed via the async `open()` factory rather than `new()` because
/// Python's `__init__` cannot be async — uniffi maps async alternate
/// constructors to `await AgentGC.open(...)` on the Python side.
pub struct AgentGC {
    inner: CoreAgentGC<SqliteStorage, AzureOpenAIClient>,
}

impl AgentGC {
    /// Open the SQLite database (running migrations on first use), build
    /// the Azure OpenAI client, and return a ready handle.
    pub async fn open(
        sqlite_url: String,
        azure_endpoint: String,
        azure_api_key: String,
        azure_deployment: String,
        azure_api_version: String,
        model: String,
    ) -> Result<Self, AgentError> {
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
        })
    }

    pub async fn extract(
        &self,
        scope: String,
        message: String,
    ) -> Result<Option<MemoryRow>, AgentError> {
        Ok(self
            .inner
            .extract(&scope, &message)
            .await?
            .map(MemoryRow::from))
    }

    pub async fn retrieve(
        &self,
        scope: String,
        query_text: String,
        limit: u32,
    ) -> Result<Vec<MemoryRow>, AgentError> {
        let rows = self
            .inner
            .retrieve(&scope, &query_text, limit as usize)
            .await?;
        Ok(rows.into_iter().map(MemoryRow::from).collect())
    }

    pub async fn consolidate(
        &self,
        agent_id: String,
        payload: String,
    ) -> Result<AgentStateRow, AgentError> {
        let state = self.inner.consolidate(&agent_id, &payload).await?;
        Ok(state.into())
    }
}

uniffi::include_scaffolding!("agentgc");
