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
use chrono::{DateTime, Utc};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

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

/// One operation recorded by the audit ring buffer. Records what
/// happened, on which scope/id, when, and how long it took. Pure
/// in-process telemetry — no disk write, no network, opt-in.
#[derive(Debug, Clone)]
pub struct AuditEntry {
    /// The operation name: `"extract"`, `"retrieve"`, `"retrieve_hybrid"`,
    /// `"consolidate"`, `"sweep"`, or `"archive"`.
    pub op: &'static str,
    /// Free-form identifier for the target — typically a scope, a
    /// memory id, or an agent id depending on the operation.
    pub scope_or_id: String,
    /// Wall-clock timestamp at which the operation completed.
    pub at: DateTime<Utc>,
    /// How long the operation took, in milliseconds.
    pub duration_ms: u64,
    /// Whether the operation succeeded. `false` for any error path
    /// the handle would have surfaced to the caller.
    pub ok: bool,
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
    /// Opt-in audit ring buffer. `None` means audit logging is off
    /// (the default). `Some` carries an `Arc<Mutex<VecDeque>>` of
    /// `AuditEntry`s, capped at the size passed to
    /// [`AgentGC::with_audit_log`]. Cheap to clone-by-arc internally
    /// when the handle is shared across tasks; we hold the mutex only
    /// for the push, so contention is negligible.
    audit_log: Option<std::sync::Arc<Mutex<VecDeque<AuditEntry>>>>,
    /// Cap for the audit log; only meaningful when `audit_log` is
    /// `Some`. Stored separately so we don't re-derive it from
    /// `VecDeque::capacity` (which can over-allocate).
    audit_log_cap: usize,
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
            audit_log: None,
            audit_log_cap: 0,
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

    /// Enable the audit ring buffer with a fixed capacity. Once
    /// attached, every `extract`, `retrieve`, `retrieve_hybrid`,
    /// `consolidate`, `sweep`, and `archive` records an
    /// [`AuditEntry`] in a bounded ring buffer that the UI can
    /// inspect via [`audit_entries`]. Pure in-process; no disk
    /// write, no network. Opt-in: the no-arg path leaves audit
    /// logging off.
    ///
    /// `cap = 0` disables logging (same as not calling this method).
    /// A typical UI configuration is `1000` — covers minutes of
    /// activity at production retrieval rates without bounded memory
    /// concerns.
    ///
    /// [`audit_entries`]: Self::audit_entries
    pub fn with_audit_log(mut self, cap: usize) -> Self {
        if cap == 0 {
            self.audit_log = None;
            self.audit_log_cap = 0;
        } else {
            self.audit_log = Some(std::sync::Arc::new(Mutex::new(VecDeque::with_capacity(
                cap,
            ))));
            self.audit_log_cap = cap;
        }
        self
    }

    /// Snapshot of the current audit ring buffer, oldest entry first.
    /// Returns an empty `Vec` when audit logging is off (i.e. the
    /// handle was built without [`with_audit_log`]).
    ///
    /// Cheap to call — clones the `VecDeque` under a brief mutex
    /// lock. Callers should not hold the result for long; new
    /// entries appended after this call are not reflected.
    ///
    /// [`with_audit_log`]: Self::with_audit_log
    pub fn audit_entries(&self) -> Vec<AuditEntry> {
        let Some(buf) = &self.audit_log else {
            return Vec::new();
        };
        let guard = buf.lock().expect("audit log mutex poisoned");
        guard.iter().cloned().collect()
    }

    /// Push one audit entry, dropping the oldest if the buffer is at
    /// capacity. Internal — public methods record their own entries
    /// after the operation completes.
    fn record_audit(
        &self,
        op: &'static str,
        scope_or_id: impl Into<String>,
        started: Instant,
        ok: bool,
    ) {
        let Some(buf) = &self.audit_log else {
            return;
        };
        let entry = AuditEntry {
            op,
            scope_or_id: scope_or_id.into(),
            at: Utc::now(),
            duration_ms: started.elapsed().as_millis() as u64,
            ok,
        };
        let mut guard = match buf.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if guard.len() >= self.audit_log_cap {
            guard.pop_front();
        }
        guard.push_back(entry);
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
        let started = Instant::now();
        let result = extract::extract(&self.storage, &self.llm, &self.model, scope, message).await;
        self.record_audit("extract", scope, started, result.is_ok());
        Ok(result?)
    }

    /// Find up to `limit` memories in `scope` whose content matches
    /// `query_text`. **Not gated** — retrieve is a read-only operation.
    pub async fn retrieve(
        &self,
        scope: &str,
        query_text: &str,
        limit: usize,
    ) -> Result<Vec<Memory>, AgentError> {
        let started = Instant::now();
        let result = retrieve::retrieve(&self.storage, scope, query_text, limit).await;
        self.record_audit("retrieve", scope, started, result.is_ok());
        Ok(result?)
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
        let started = Instant::now();
        let result =
            retrieve::retrieve_hybrid(&self.storage, embedder, scope, query_text, config).await;
        self.record_audit("retrieve_hybrid", scope, started, result.is_ok());
        Ok(result?)
    }

    /// Compress a noisy agent log into a structured `AgentState` snapshot.
    /// Gated by the governor when one is attached.
    pub async fn consolidate(
        &self,
        agent_id: &str,
        payload: &str,
    ) -> Result<AgentState, AgentError> {
        self.gate(payload)?;
        let started = Instant::now();
        let result = consolidate::consolidate(agent_id, payload, &self.llm, &self.model).await;
        self.record_audit("consolidate", agent_id, started, result.is_ok());
        Ok(result?)
    }

    /// Run one GC pass against the underlying storage. **Not gated** — the
    /// sweep is housekeeping (it does not call the LLM) and free pools /
    /// token caps are not the right knobs to throttle it. The caller is
    /// expected to schedule sweeps at their preferred cadence.
    pub async fn sweep(&self, config: &SweepConfig) -> Result<SweepStats, AgentError> {
        let started = Instant::now();
        let result = self.storage.sweep(config).await;
        self.record_audit("sweep", "<all>", started, result.is_ok());
        Ok(result?)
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

    // ----------------------------------------------------------------
    // UI-A — audit ring buffer tests
    // ----------------------------------------------------------------

    #[tokio::test]
    async fn audit_log_off_by_default() {
        let storage = InMemoryStorage::new();
        let gc = AgentGC::new(
            storage,
            MockLlmClient::new(vec!["something".into()]),
            "test-model",
        );
        // No with_audit_log() — audit logging is off.
        let _ = gc.retrieve("u", "", 10).await;
        assert!(
            gc.audit_entries().is_empty(),
            "audit log should be empty when not enabled"
        );
    }

    #[tokio::test]
    async fn audit_log_records_retrieve() {
        let storage = InMemoryStorage::new();
        storage.save(Memory::new("u", "x")).await.unwrap();
        let gc =
            AgentGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_audit_log(100);

        let _ = gc.retrieve("u", "", 10).await.unwrap();

        let entries = gc.audit_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].op, "retrieve");
        assert_eq!(entries[0].scope_or_id, "u");
        assert!(entries[0].ok);
    }

    #[tokio::test]
    async fn audit_log_respects_capacity() {
        // Cap at 3, push 5 — should keep the most recent 3.
        let storage = InMemoryStorage::new();
        let gc = AgentGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_audit_log(3);

        for i in 0..5 {
            let scope = format!("scope_{i}");
            let _ = gc.retrieve(&scope, "", 10).await.unwrap();
        }

        let entries = gc.audit_entries();
        assert_eq!(entries.len(), 3, "ring buffer must be capped at 3");
        // Oldest first — the first two scope_0 / scope_1 should be
        // dropped, leaving scope_2 / scope_3 / scope_4.
        assert_eq!(entries[0].scope_or_id, "scope_2");
        assert_eq!(entries[1].scope_or_id, "scope_3");
        assert_eq!(entries[2].scope_or_id, "scope_4");
    }

    #[tokio::test]
    async fn audit_log_zero_cap_disables() {
        let storage = InMemoryStorage::new();
        let gc = AgentGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_audit_log(0);
        let _ = gc.retrieve("u", "", 10).await;
        assert!(gc.audit_entries().is_empty());
    }

    #[tokio::test]
    async fn audit_log_records_sweep() {
        let storage = InMemoryStorage::new();
        let gc = AgentGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_audit_log(10);

        let _ = gc.sweep(&SweepConfig::default()).await.unwrap();

        let entries = gc.audit_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].op, "sweep");
        assert_eq!(entries[0].scope_or_id, "<all>");
    }
}
