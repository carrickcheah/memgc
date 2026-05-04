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
use agentgc_core::schema::AgentState;
use agentgc_core::storage::SqliteStorage;
use agentgc_core::{AgentError as CoreAgentError, AgentGC as CoreAgentGC};

/// FFI-friendly error envelope.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("governor: {0}")]
    Governor(String),
    #[error("extract: {0}")]
    Extract(String),
    #[error("retrieve: {0}")]
    Retrieve(String),
    #[error("consolidate: {0}")]
    Consolidate(String),
}

impl From<CoreAgentError> for AgentError {
    fn from(err: CoreAgentError) -> Self {
        match err {
            CoreAgentError::Governor(e) => AgentError::Governor(e.to_string()),
            CoreAgentError::Extract(e) => AgentError::Extract(e.to_string()),
            CoreAgentError::Retrieve(e) => AgentError::Retrieve(e.to_string()),
            CoreAgentError::Consolidate(e) => AgentError::Consolidate(e.to_string()),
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

/// FFI-friendly snapshot. Only the durable, easily-marshalled fields are
/// exposed; full AgentState YAML round-trips remain a Rust-side concern.
#[derive(Debug, Clone)]
pub struct AgentStateRow {
    pub id: String,
    pub last_gc_timestamp_iso: String,
    pub learned_rules: Vec<String>,
}

impl From<AgentState> for AgentStateRow {
    fn from(s: AgentState) -> Self {
        Self {
            id: s.id,
            last_gc_timestamp_iso: s.last_gc_timestamp.to_rfc3339(),
            learned_rules: s.learned_rules,
        }
    }
}

/// Public Python-facing AgentGC handle.
///
/// Each method blocks the calling thread on a tokio runtime owned by
/// the inner client. uniffi's async support marshals this as a Python
/// `async def`.
pub struct AgentGC {
    inner: CoreAgentGC<SqliteStorage, AzureOpenAIClient>,
}

impl AgentGC {
    /// Open the SQLite database (running migrations on first use), build
    /// the Azure OpenAI client, and return a ready handle.
    pub async fn new(
        sqlite_url: String,
        azure_endpoint: String,
        azure_api_key: String,
        azure_deployment: String,
        azure_api_version: String,
        model: String,
    ) -> Result<Self, AgentError> {
        let storage = SqliteStorage::open(&sqlite_url)
            .await
            .map_err(|e| AgentError::Extract(format!("sqlite open: {e}")))?;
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
