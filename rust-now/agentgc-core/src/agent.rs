//! `AgentGC<S, L>` — the top-level handle.
//!
//! Wraps a storage backend, an LLM client, and an optional governor.
//! Every public memory operation flows through this struct — the
//! governor (if attached) intercepts `extract` and `consolidate` to
//! enforce the 1k-free-uses / 50k-token-cap / license-key contract.
//!
//! The free functions (`extract`, `retrieve`, `consolidate`) remain
//! accessible via their modules for callers who need to bypass the
//! governor; the `AgentGC` methods are the recommended path.

use crate::consolidate::{self, ConsolidateError};
use crate::extract::{self, ExtractError};
use crate::governor::{Governor, GovernorError};
use crate::llm::LlmClient;
use crate::memory::Memory;
use crate::retrieve::{self, RetrieveError};
use crate::schema::AgentState;
use crate::storage::{Storage, StorageError, SweepConfig, SweepStats};
use crate::tokenize::count_tokens;

/// Top-level error type covering everything that can go wrong on an
/// `AgentGC` operation.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    /// The governor refused the call (cap exceeded, license invalid).
    #[error("governor: {0}")]
    Governor(#[from] GovernorError),

    /// Extraction failure (LLM, storage, or output validation).
    #[error("extract: {0}")]
    Extract(#[from] ExtractError),

    /// Retrieve failure.
    #[error("retrieve: {0}")]
    Retrieve(#[from] RetrieveError),

    /// Consolidation failure.
    #[error("consolidate: {0}")]
    Consolidate(#[from] ConsolidateError),

    /// A direct storage call failed (sweep, etc.).
    #[error("storage: {0}")]
    Storage(#[from] StorageError),
}

/// Top-level AgentGC handle.
///
/// Build with [`AgentGC::new`] for the no-governor path, or chain
/// [`Self::with_governor`] / [`Self::with_license`] for the governed path.
pub struct AgentGC<S, L> {
    storage: S,
    llm: L,
    model: String,
    governor: Option<Governor>,
    license_key: Option<String>,
}

impl<S: Storage, L: LlmClient> AgentGC<S, L> {
    /// Build a new handle. No governor by default — use
    /// [`Self::with_governor`] to attach one.
    pub fn new(storage: S, llm: L, model: impl Into<String>) -> Self {
        Self {
            storage,
            llm,
            model: model.into(),
            governor: None,
            license_key: None,
        }
    }

    /// Attach a governor. When attached, every `extract` and
    /// `consolidate` call counts tokens via `tiktoken-rs` and asks the
    /// governor for permission before proceeding. `retrieve` is read-only
    /// and bypasses the governor.
    pub fn with_governor(mut self, governor: Governor) -> Self {
        self.governor = Some(governor);
        self
    }

    /// Attach a license key. Forwarded to the governor on every gated
    /// call; if valid, removes the size cap.
    pub fn with_license(mut self, key: impl Into<String>) -> Self {
        self.license_key = Some(key.into());
        self
    }

    /// Borrow the underlying storage.
    pub fn storage(&self) -> &S {
        &self.storage
    }

    /// Borrow the underlying LLM client.
    pub fn llm(&self) -> &L {
        &self.llm
    }

    /// The configured model identifier.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Borrow the attached governor, if any.
    pub fn governor(&self) -> Option<&Governor> {
        self.governor.as_ref()
    }

    /// Distill one message into a `Memory` row, save it. Returns `None`
    /// when the LLM judged the message non-durable. Gated by the governor
    /// when one is attached.
    pub async fn extract(&self, scope: &str, message: &str) -> Result<Option<Memory>, AgentError> {
        self.gate(message)?;
        Ok(extract::extract(&self.storage, &self.llm, &self.model, scope, message).await?)
    }

    /// Find up to `limit` memories in `scope` whose content matches
    /// `query_text`. **Not gated** — retrieve is a read-only operation.
    pub async fn retrieve(
        &self,
        scope: &str,
        query_text: &str,
        limit: usize,
    ) -> Result<Vec<Memory>, AgentError> {
        Ok(retrieve::retrieve(&self.storage, scope, query_text, limit).await?)
    }

    /// Hybrid recall — vector cosine + BM25 lexical, ID-merged. Uses
    /// the supplied `embedder` to produce the query vector once, then
    /// runs the two storage channels concurrently. **Not gated** —
    /// like `retrieve`, this is read-only. See [`retrieve_hybrid`] for
    /// the scoring contract.
    ///
    /// The embedder is passed per-call rather than stored on the
    /// handle so the same `AgentGC` instance can serve multiple
    /// retrieval embedder configurations (M9's BYO contract).
    ///
    /// [`retrieve_hybrid`]: crate::retrieve::retrieve_hybrid
    pub async fn retrieve_hybrid<E: crate::llm::Embedder>(
        &self,
        embedder: &E,
        scope: &str,
        query_text: &str,
        config: &crate::retrieve::RetrieveConfig,
    ) -> Result<Vec<Memory>, AgentError> {
        Ok(retrieve::retrieve_hybrid(&self.storage, embedder, scope, query_text, config).await?)
    }

    /// Compress a noisy agent log into a structured `AgentState` snapshot.
    /// Gated by the governor when one is attached.
    pub async fn consolidate(
        &self,
        agent_id: &str,
        payload: &str,
    ) -> Result<AgentState, AgentError> {
        self.gate(payload)?;
        Ok(consolidate::consolidate(agent_id, payload, &self.llm, &self.model).await?)
    }

    /// Run one GC pass against the underlying storage. **Not gated** — the
    /// sweep is housekeeping (it does not call the LLM) and free pools /
    /// token caps are not the right knobs to throttle it. The caller is
    /// expected to schedule sweeps at their preferred cadence.
    pub async fn sweep(&self, config: &SweepConfig) -> Result<SweepStats, AgentError> {
        Ok(self.storage.sweep(config).await?)
    }

    /// Archive a memory by id. The row stays in storage but is filtered
    /// out of `retrieve()` and `sweep()`. Use [`history`] to walk the
    /// full version chain including archived versions.
    ///
    /// [`history`]: Self::history
    pub async fn archive(&self, id: uuid::Uuid) -> Result<(), AgentError> {
        Ok(self.storage.archive(id).await?)
    }

    /// Return every version of a memory's lineage chain, ordered by
    /// `version` ascending. Includes Active + Archived + Deleted rows
    /// so audit and rollback flows have a complete picture.
    pub async fn history(&self, lineage_id: uuid::Uuid) -> Result<Vec<Memory>, AgentError> {
        Ok(self.storage.history(lineage_id).await?)
    }

    /// Internal: ask the governor whether `payload` is allowed. No-op when
    /// no governor is attached. Both call sites discard the `Decision` so
    /// we don't propagate it.
    fn gate(&self, payload: &str) -> Result<(), AgentError> {
        let Some(governor) = &self.governor else {
            return Ok(());
        };
        let tokens = count_tokens(payload);
        governor.check(tokens, self.license_key.as_deref())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governor::GovernorConfig;
    use crate::llm::MockLlmClient;
    use crate::storage::InMemoryStorage;

    fn build() -> AgentGC<InMemoryStorage, MockLlmClient> {
        AgentGC::new(
            InMemoryStorage::new(),
            MockLlmClient::new(vec![
                "User prefers blue.".into(),
                "User dislikes popups.".into(),
            ]),
            "test-model",
        )
    }

    #[tokio::test]
    async fn extract_writes_to_storage_via_handle() {
        let gc = build();
        let m = gc
            .extract("user:alice", "I like blue")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(m.scope, "user:alice");

        let stored = gc.retrieve("user:alice", "", 10).await.unwrap();
        assert_eq!(stored.len(), 1);
    }

    #[tokio::test]
    async fn end_to_end_extract_then_retrieve_via_handle() {
        let gc = build();
        gc.extract("u", "I like blue").await.unwrap();
        gc.extract("u", "popups bad").await.unwrap();

        let blue = gc.retrieve("u", "blue", 10).await.unwrap();
        assert_eq!(blue.len(), 1);
        assert!(blue[0].content.contains("blue"));
    }

    #[tokio::test]
    async fn consolidate_via_handle_returns_agent_state() {
        let canonical = r#"
id: "main"
last_gc_timestamp: "2026-05-04T08:00:00Z"
learned_rules:
  - "user prefers blue"
"#;
        let gc = AgentGC::new(
            InMemoryStorage::new(),
            MockLlmClient::with_response(canonical),
            "test-model",
        );
        let state = gc.consolidate("main", "noisy log").await.unwrap();
        assert_eq!(state.id, "main");
        assert_eq!(state.learned_rules.len(), 1);
    }

    #[tokio::test]
    async fn accessor_methods_expose_internals() {
        let gc = build();
        assert_eq!(gc.model(), "test-model");
        assert!(gc.governor().is_none(), "no governor by default");
        let _: &InMemoryStorage = gc.storage();
        let _: &MockLlmClient = gc.llm();
    }

    /// Wire the governor to allow only 2 free uses, then verify a third
    /// large call is rejected with a PayloadTooLarge translated through
    /// AgentError::Governor.
    #[tokio::test]
    async fn governor_blocks_large_payload_after_free_pool_exhausted() {
        let gov = Governor::new(
            GovernorConfig {
                free_uses_limit: 2,
                token_cap: 5, // tiny cap to make rejection easy
                license_pubkey_pem: None,
            },
            0,
        );
        let gc = AgentGC::new(
            InMemoryStorage::new(),
            MockLlmClient::new(vec!["User likes blue.".into(), "User likes red.".into()]),
            "test-model",
        )
        .with_governor(gov);

        // First two calls — free pool, any size allowed.
        assert!(gc.extract("u", "I like blue").await.is_ok());
        assert!(gc.extract("u", "I like red").await.is_ok());

        // Third call — exceeds the 5-token cap (tiktoken counts ~4-6 for
        // this kind of phrase, so a longer payload definitely fails).
        let err = gc
            .extract(
                "u",
                "this is a long message that exceeds the tiny test cap easily",
            )
            .await
            .unwrap_err();
        assert!(matches!(err, AgentError::Governor(_)));
    }

    #[tokio::test]
    async fn sweep_via_handle_collects_low_scoring_row() {
        // End-to-end: AgentGC::sweep delegates to Storage::sweep and
        // surfaces the stats unchanged. M7b uses score-based collection,
        // so we construct a deliberately low-score row (ancient, no
        // recall, no importance) to trip the default threshold.
        use crate::memory::Memory;
        use crate::storage::SweepConfig;
        use chrono::{Duration, Utc};
        let storage = InMemoryStorage::new();
        let mut dead = Memory::new("u", "dead");
        dead.importance = 0.0;
        dead.created_at = Utc::now() - Duration::days(120); // recency ≈ 0.003
        storage.save(dead).await.unwrap();

        let gc = AgentGC::new(storage, MockLlmClient::new(vec![]), "test-model");
        let stats = gc.sweep(&SweepConfig::default()).await.unwrap();
        assert_eq!(stats.scanned, 1);
        assert_eq!(stats.collected, 1);

        let remaining = gc.retrieve("u", "", 10).await.unwrap();
        assert!(remaining.is_empty());
    }

    #[tokio::test]
    async fn retrieve_bypasses_governor() {
        // retrieve() is read-only and should NOT count against the
        // governor. Even with a 0-call free pool and 0-token cap, it
        // should still work.
        let gov = Governor::new(
            GovernorConfig {
                free_uses_limit: 0,
                token_cap: 0,
                license_pubkey_pem: None,
            },
            999, // pool already burned
        );
        let storage = InMemoryStorage::new();
        storage
            .save(Memory::new("u", "preserved fact"))
            .await
            .unwrap();

        let gc = AgentGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_governor(gov);

        // Should succeed despite governor's restrictive config.
        let results = gc.retrieve("u", "", 10).await.unwrap();
        assert_eq!(results.len(), 1);
    }
}
