//! `AgentGC<S, L>` — the top-level handle.
//!
//! Wraps a storage backend and an LLM client. Every public memory operation
//! flows through this struct — that's where M5's governor will intercept
//! calls (use counter, 50k token cap, license-key gating). M6's uniffi
//! bindings will expose this same struct as the Python entry point.
//!
//! The free functions (`extract`, `retrieve`, `consolidate`) remain
//! accessible via their modules for callers who need fine-grained control,
//! but the `AgentGC` methods are the recommended path.

use crate::consolidate::{self, ConsolidateError};
use crate::extract::{self, ExtractError};
use crate::llm::LlmClient;
use crate::memory::Memory;
use crate::retrieve::{self, RetrieveError};
use crate::schema::AgentState;
use crate::storage::Storage;

/// Top-level AgentGC handle. Construct once per process; clone is cheap if
/// the underlying storage and LLM client implement `Clone`.
pub struct AgentGC<S, L> {
    storage: S,
    llm: L,
    model: String,
}

impl<S: Storage, L: LlmClient> AgentGC<S, L> {
    /// Build a new handle with the given storage, LLM client, and default
    /// model identifier. The model is used for every LLM call unless
    /// overridden by a future per-call API.
    pub fn new(storage: S, llm: L, model: impl Into<String>) -> Self {
        Self {
            storage,
            llm,
            model: model.into(),
        }
    }

    /// Borrow the underlying storage. Useful for direct queries that don't
    /// need to go through the AgentGC API.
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

    /// Distill one message into a `Memory` row, save it. Returns `None`
    /// when the LLM judged the message non-durable (SKIP sentinel).
    pub async fn extract(
        &self,
        scope: &str,
        message: &str,
    ) -> Result<Option<Memory>, ExtractError> {
        extract::extract(&self.storage, &self.llm, &self.model, scope, message).await
    }

    /// Find up to `limit` memories in `scope` whose content matches
    /// `query_text` (case-insensitive substring; pass `""` for no filter).
    pub async fn retrieve(
        &self,
        scope: &str,
        query_text: &str,
        limit: usize,
    ) -> Result<Vec<Memory>, RetrieveError> {
        retrieve::retrieve(&self.storage, scope, query_text, limit).await
    }

    /// Compress a noisy agent log into a structured `AgentState` snapshot
    /// for the next LLM turn. Does not touch storage (Q2 lock).
    pub async fn consolidate(
        &self,
        agent_id: &str,
        payload: &str,
    ) -> Result<AgentState, ConsolidateError> {
        consolidate::consolidate(agent_id, payload, &self.llm, &self.model).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // storage() and llm() borrows compile and produce non-null refs:
        let _: &InMemoryStorage = gc.storage();
        let _: &MockLlmClient = gc.llm();
    }
}
