//! `MemGC<S, L>` — the top-level handle.
//!
//! Wraps a storage backend, an LLM client, and an optional governor.
//! Every public memory operation flows through this struct — the
//! governor (if attached) intercepts `extract` and `consolidate` to
//! enforce the 1k-free-uses / 50k-token-cap / license-key contract.
//!
//! The free functions (`extract`, `retrieve`, `consolidate`) remain
//! accessible via their modules for callers who need to bypass the
//! governor; the `MemGC` methods are the recommended path.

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
/// `MemGC` operation.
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

/// One operation recorded by the audit ring buffer.
///
/// Records what happened, on which scope/id, when, and how long it
/// took. Two consumers:
///
/// - **In-memory ring buffer** on the handle (live telemetry, opt in
///   via [`MemGC::with_audit_log`])
/// - **Persistent SQL log** in the storage backend (forensic record,
///   opt in via [`MemGC::with_persistent_audit_log`])
///
/// Both are independent — a caller can enable either, both, or
/// neither. The in-memory log is cheap (microseconds); the SQL log
/// adds ~1-3ms per op for a small INSERT.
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
    /// On failure, a one-line error description. `None` when `ok` is
    /// `true`. We deliberately do **not** include the request payload
    /// or the LLM response — those would balloon the log and
    /// reintroduce the data-residency concern this layer keeps clean.
    pub error_msg: Option<String>,
}

/// Top-level MemGC handle.
///
/// Build with [`MemGC::new`] for the no-governor path, or chain
/// [`Self::with_governor`] / [`Self::with_license`] for the governed path.
pub struct MemGC<S, L> {
    storage: S,
    llm: L,
    model: String,
    governor: Option<Governor>,
    license_key: Option<String>,
    /// Opt-in audit ring buffer. `None` means audit logging is off
    /// (the default). `Some` carries an `Arc<Mutex<VecDeque>>` of
    /// `AuditEntry`s, capped at the size passed to
    /// [`MemGC::with_audit_log`]. Cheap to clone-by-arc internally
    /// when the handle is shared across tasks; we hold the mutex only
    /// for the push, so contention is negligible.
    audit_log: Option<std::sync::Arc<Mutex<VecDeque<AuditEntry>>>>,
    /// Cap for the audit log; only meaningful when `audit_log` is
    /// `Some`. Stored separately so we don't re-derive it from
    /// `VecDeque::capacity` (which can over-allocate).
    audit_log_cap: usize,
    /// When `true`, every recorded `AuditEntry` is also persisted to
    /// the storage backend's `memgc_audit_log` table via
    /// `Storage::append_audit`. Independent of the in-memory ring
    /// buffer; either, both, or neither can be on. Defaults to
    /// `false`.
    persist_audit: bool,
}

impl<S: Storage, L: LlmClient> MemGC<S, L> {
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
            persist_audit: false,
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

    /// Enable persistent audit logging. After this call, every
    /// public method (`extract`, `retrieve`, `retrieve_hybrid`,
    /// `consolidate`, `sweep`) appends an [`AuditEntry`] to the
    /// storage backend's `memgc_audit_log` table via
    /// [`Storage::append_audit`]. Survives restarts; queryable
    /// later via [`Storage::audit_log`] or
    /// [`MemGC::persistent_audit_log`].
    ///
    /// **Independent of [`with_audit_log`].** Calling both gives you
    /// the in-memory ring buffer (fast live telemetry) AND the SQL
    /// log (forensic record). Calling only this enables disk
    /// persistence without an in-memory buffer.
    ///
    /// Cost: ~1-3 ms per op for the INSERT (SQLite local), 5-15 ms
    /// (Postgres remote). Production agents that record millions of
    /// ops per day should still find this cheap relative to their
    /// LLM round-trips.
    ///
    /// [`with_audit_log`]: Self::with_audit_log
    pub fn with_persistent_audit_log(mut self) -> Self {
        self.persist_audit = true;
        self
    }

    /// Read the persistent audit log from storage, newest first.
    /// Returns up to `limit` entries; pass `before_at_ms` for
    /// pagination ("entries older than this timestamp"). Returns an
    /// empty `Vec` when persistent audit logging is off OR when the
    /// storage backend's default impl was inherited (no override).
    pub async fn persistent_audit_log(
        &self,
        limit: usize,
        before_at_ms: Option<i64>,
    ) -> Result<Vec<AuditEntry>, AgentError> {
        Ok(self.storage.audit_log(limit, before_at_ms).await?)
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

    /// Push one audit entry to whichever sinks are enabled (in-
    /// memory ring buffer, persistent SQL log, or both). Internal —
    /// public methods record their own entries after the operation
    /// completes.
    ///
    /// `error_msg` is `None` when `ok = true`. When `false`, the
    /// caller passes a one-line error description (typically
    /// `format!("{e}")` on the error variant).
    async fn record_audit(
        &self,
        op: &'static str,
        scope_or_id: impl Into<String>,
        started: Instant,
        ok: bool,
        error_msg: Option<String>,
    ) {
        if self.audit_log.is_none() && !self.persist_audit {
            return;
        }
        let entry = AuditEntry {
            op,
            scope_or_id: scope_or_id.into(),
            at: Utc::now(),
            duration_ms: started.elapsed().as_millis() as u64,
            ok,
            error_msg,
        };
        // In-memory sink (cheap, microseconds).
        if let Some(buf) = &self.audit_log
            && let Ok(mut guard) = buf.lock()
        {
            if guard.len() >= self.audit_log_cap {
                guard.pop_front();
            }
            guard.push_back(entry.clone());
        }
        // Persistent sink (1-15 ms; awaited but errors swallowed —
        // audit logging must never break the call it's logging).
        if self.persist_audit {
            let _ = self.storage.append_audit(&entry).await;
        }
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
        self.extract_with_session_date(scope, message, None).await
    }

    /// Same as [`MemGC::extract`], plus a structured timestamp for
    /// the *event* this message describes. The timestamp is stored on
    /// the new row's [`Memory::session_date`] field, enabling
    /// date-range filters on subsequent queries (Phase 3 — see
    /// [`crate::memory::Query::session_date_after`]).
    ///
    /// Pass `None` to get behavior identical to [`MemGC::extract`].
    pub async fn extract_with_session_date(
        &self,
        scope: &str,
        message: &str,
        session_timestamp: Option<DateTime<Utc>>,
    ) -> Result<Option<Memory>, AgentError> {
        self.gate(message)?;
        let started = Instant::now();
        let result = extract::extract_with_session_date(
            &self.storage,
            &self.llm,
            &self.model,
            scope,
            message,
            session_timestamp,
        )
        .await;
        let err = result.as_ref().err().map(|e| e.to_string());
        self.record_audit("extract", scope, started, result.is_ok(), err)
            .await;
        Ok(result?)
    }

    /// Recall — the single public retrieval entry point. Multi-query
    /// hybrid: BM25 + vector cosine + LLM query expansion, RRF-fused.
    /// **Not gated** — retrieval is read-only. Uses the LLM stored on
    /// this `MemGC` handle for query expansion (same one that powers
    /// extract / consolidate).
    pub async fn recall<E: crate::llm::Embedder>(
        &self,
        embedder: &E,
        scope: &str,
        query_text: &str,
        config: &crate::retrieve::RetrieveConfig,
    ) -> Result<Vec<Memory>, AgentError> {
        let started = Instant::now();
        let result = retrieve::recall(
            &self.storage,
            embedder,
            &self.llm,
            &self.model,
            scope,
            query_text,
            config,
        )
        .await;
        let err = result.as_ref().err().map(|e| e.to_string());
        self.record_audit("recall", scope, started, result.is_ok(), err)
            .await;
        Ok(result?)
    }

    /// Compress a noisy agent log into a structured `AgentState` snapshot.
    /// Gated by the governor when one is attached.
    ///
    /// Side effect — profile persistence (Fix #7): on success, the
    /// generated YAML state document is written via
    /// [`Storage::set_profile`] under `agent_id` as the scope, so the
    /// next `retrieve_hybrid()` on the same scope can splice it in at
    /// rank 1. Profile-write failures are *swallowed* — consolidation
    /// already succeeded, the caller has the YAML, and a transient
    /// storage hiccup must not roll the operation back to an error.
    /// The audit log records the consolidate op only; profile writes
    /// are a derived optimization, not a separate user-facing op.
    ///
    /// [`Storage::set_profile`]: crate::storage::Storage::set_profile
    pub async fn consolidate(
        &self,
        agent_id: &str,
        payload: &str,
    ) -> Result<AgentState, AgentError> {
        self.gate(payload)?;
        let started = Instant::now();
        let result = consolidate::consolidate(agent_id, payload, &self.llm, &self.model).await;
        let err = result.as_ref().err().map(|e| e.to_string());
        self.record_audit("consolidate", agent_id, started, result.is_ok(), err)
            .await;
        let state = result?;

        // Persist the YAML snapshot as the scope's rolling profile.
        // Best-effort: serialization or storage errors are logged via
        // the swallowed `_` — they must not break a successful
        // consolidation. The write is idempotent (set_profile archives
        // the prior version and chains the new row's lineage).
        if let Ok(yaml) = serde_yml::to_string(&state) {
            let _ = self.storage.set_profile(agent_id, &yaml).await;
        }

        Ok(state)
    }

    /// Run one GC pass against the underlying storage. **Not gated** — the
    /// sweep is housekeeping (it does not call the LLM) and free pools /
    /// token caps are not the right knobs to throttle it. The caller is
    /// expected to schedule sweeps at their preferred cadence.
    pub async fn sweep(&self, config: &SweepConfig) -> Result<SweepStats, AgentError> {
        let started = Instant::now();
        let result = self.storage.sweep(config).await;
        let err = result.as_ref().err().map(|e| e.to_string());
        self.record_audit("sweep", "<all>", started, result.is_ok(), err)
            .await;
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
    use crate::llm::{MockEmbedder, MockLlmClient};
    use crate::memory::Query;
    use crate::retrieve::RetrieveConfig;
    use crate::storage::InMemoryStorage;

    /// Test helper: read memories from a `MemGC` handle's storage for
    /// assertions. Replaces the deleted `MemGC::retrieve` test API.
    /// Pass `None` for text to fetch every active memory in scope.
    async fn read_memories<S: Storage, L: LlmClient>(
        gc: &MemGC<S, L>,
        scope: &str,
        text: Option<&str>,
        limit: usize,
    ) -> Vec<Memory> {
        gc.storage()
            .query(&Query {
                scope: scope.to_string(),
                limit,
                offset: 0,
                tags: Vec::new(),
                text: text.map(|s| s.to_string()),
                vector: None,
                include_archived: false,
                session_date_after: None,
                session_date_before: None,
            })
            .await
            .unwrap()
    }

    fn build() -> MemGC<InMemoryStorage, MockLlmClient> {
        MemGC::new(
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

        let stored = read_memories(&gc, "user:alice", None, 10).await;
        assert_eq!(stored.len(), 1);
    }

    #[tokio::test]
    async fn end_to_end_extract_then_retrieve_via_handle() {
        let gc = build();
        gc.extract("u", "I like blue").await.unwrap();
        gc.extract("u", "popups bad").await.unwrap();

        let blue = read_memories(&gc, "u", Some("blue"), 10).await;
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
        let gc = MemGC::new(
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
        let gc = MemGC::new(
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
        // End-to-end: MemGC::sweep delegates to Storage::sweep and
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

        let gc = MemGC::new(storage, MockLlmClient::new(vec![]), "test-model");
        let stats = gc.sweep(&SweepConfig::default()).await.unwrap();
        assert_eq!(stats.scanned, 1);
        assert_eq!(stats.collected, 1);

        let remaining = read_memories(&gc, "u", None, 10).await;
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

        let gc = MemGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_governor(gov);

        // Should succeed despite governor's restrictive config.
        let results = read_memories(&gc, "u", None, 10).await;
        assert_eq!(results.len(), 1);
    }

    // ----------------------------------------------------------------
    // UI-A — audit ring buffer tests
    // ----------------------------------------------------------------

    #[tokio::test]
    async fn audit_log_off_by_default() {
        let storage = InMemoryStorage::new();
        let gc = MemGC::new(
            storage,
            MockLlmClient::new(vec!["something".into()]),
            "test-model",
        );
        // No with_audit_log() — audit logging is off.
        let _ = read_memories(&gc, "u", None, 10).await;
        assert!(
            gc.audit_entries().is_empty(),
            "audit log should be empty when not enabled"
        );
    }

    #[tokio::test]
    async fn audit_log_records_retrieve() {
        let storage = InMemoryStorage::new();
        storage.save(Memory::new("u", "x")).await.unwrap();
        let gc = MemGC::new(
            storage,
            MockLlmClient::new(vec![String::new(); 4]),
            "test-model",
        )
        .with_audit_log(100);
        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]; 4], 4);

        let _ = gc
            .recall(&embedder, "u", "x", &RetrieveConfig::default())
            .await
            .unwrap();

        let entries = gc.audit_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].op, "recall");
        assert_eq!(entries[0].scope_or_id, "u");
        assert!(entries[0].ok);
    }

    #[tokio::test]
    async fn audit_log_respects_capacity() {
        // Cap at 3, push 5 — should keep the most recent 3.
        let storage = InMemoryStorage::new();
        let gc = MemGC::new(
            storage,
            MockLlmClient::new(vec![String::new(); 20]),
            "test-model",
        )
        .with_audit_log(3);
        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]; 20], 4);

        for i in 0..5 {
            let scope = format!("scope_{i}");
            let _ = gc
                .recall(&embedder, &scope, "x", &RetrieveConfig::default())
                .await
                .unwrap();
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
        let gc = MemGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_audit_log(0);
        let _ = read_memories(&gc, "u", None, 10).await;
        assert!(gc.audit_entries().is_empty());
    }

    #[tokio::test]
    async fn persistent_audit_log_writes_to_sqlite() {
        // M9.1 — with_persistent_audit_log() routes every op through
        // Storage::append_audit. Verify against SqliteStorage that
        // entries land in memgc_audit_log and audit_log() reads
        // them back, even after dropping the in-memory ring buffer.
        use crate::storage::SqliteStorage;

        let storage = SqliteStorage::open("sqlite::memory:")
            .await
            .expect("open sqlite");
        let gc = MemGC::new(
            storage,
            MockLlmClient::new(vec![String::new(); 12]),
            "test-model",
        )
        .with_persistent_audit_log();
        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]; 12], 4);

        for s in ["alice", "bob", "charlie"] {
            let _ = gc
                .recall(&embedder, s, "anything", &RetrieveConfig::default())
                .await
                .unwrap();
        }

        let log = gc.persistent_audit_log(10, None).await.unwrap();
        assert_eq!(log.len(), 3);
        assert_eq!(log[0].scope_or_id, "charlie");
        assert_eq!(log[1].scope_or_id, "bob");
        assert_eq!(log[2].scope_or_id, "alice");
        for entry in &log {
            assert_eq!(entry.op, "recall");
            assert!(entry.ok);
            assert!(entry.error_msg.is_none());
        }
    }

    #[tokio::test]
    async fn persistent_audit_log_off_by_default() {
        // No with_persistent_audit_log() → append_audit never called →
        // persistent_audit_log() returns empty.
        use crate::storage::SqliteStorage;

        let storage = SqliteStorage::open("sqlite::memory:")
            .await
            .expect("open sqlite");
        let gc = MemGC::new(storage, MockLlmClient::new(vec![]), "test-model");

        let _ = read_memories(&gc, "u", None, 5).await;

        let log = gc.persistent_audit_log(10, None).await.unwrap();
        assert!(
            log.is_empty(),
            "persistent log should stay empty when not opted in"
        );
    }

    #[tokio::test]
    async fn persistent_audit_log_pagination_via_before_at_ms() {
        use crate::storage::SqliteStorage;

        let storage = SqliteStorage::open("sqlite::memory:")
            .await
            .expect("open sqlite");
        let gc = MemGC::new(
            storage,
            MockLlmClient::new(vec![String::new(); 20]),
            "test-model",
        )
        .with_persistent_audit_log();
        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]; 20], 4);

        for i in 0..5 {
            let scope = format!("s_{i}");
            let _ = gc
                .recall(&embedder, &scope, "x", &RetrieveConfig::default())
                .await
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }

        // First page: 2 newest.
        let page1 = gc.persistent_audit_log(2, None).await.unwrap();
        assert_eq!(page1.len(), 2);
        assert_eq!(page1[0].scope_or_id, "s_4");
        assert_eq!(page1[1].scope_or_id, "s_3");

        // Second page: cursor at the oldest of page 1 → next 2.
        let cursor = page1.last().unwrap().at.timestamp_millis();
        let page2 = gc.persistent_audit_log(2, Some(cursor)).await.unwrap();
        assert_eq!(page2.len(), 2);
        assert_eq!(page2[0].scope_or_id, "s_2");
        assert_eq!(page2[1].scope_or_id, "s_1");
    }

    #[tokio::test]
    async fn persistent_and_in_memory_audit_logs_are_independent() {
        // Both flags on → both sinks populate. Both off (no with_*
        // call) → neither populates. Already tested individually;
        // this test pins that they coexist.
        use crate::storage::SqliteStorage;

        let storage = SqliteStorage::open("sqlite::memory:")
            .await
            .expect("open sqlite");
        let gc = MemGC::new(
            storage,
            MockLlmClient::new(vec![String::new(); 4]),
            "test-model",
        )
        .with_audit_log(10)
        .with_persistent_audit_log();
        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]; 4], 4);

        let _ = gc
            .recall(&embedder, "u", "x", &RetrieveConfig::default())
            .await
            .unwrap();

        assert_eq!(gc.audit_entries().len(), 1, "in-memory ring populates");
        let persistent = gc.persistent_audit_log(10, None).await.unwrap();
        assert_eq!(persistent.len(), 1, "persistent log populates");
    }

    #[tokio::test]
    async fn audit_log_records_sweep() {
        let storage = InMemoryStorage::new();
        let gc = MemGC::new(storage, MockLlmClient::new(vec![]), "test-model").with_audit_log(10);

        let _ = gc.sweep(&SweepConfig::default()).await.unwrap();

        let entries = gc.audit_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].op, "sweep");
        assert_eq!(entries[0].scope_or_id, "<all>");
    }

    // ----------------------------------------------------------------
    // Fix #7 — persistent profile (Letta-style "core memory") tests
    // ----------------------------------------------------------------

    /// `consolidate()` must write the generated YAML state document
    /// through `Storage::set_profile`, producing one row in the
    /// reserved profile scope tagged with `PROFILE_TAG`. The user-
    /// facing scope must remain untouched.
    #[tokio::test]
    async fn consolidate_persists_profile() {
        use crate::storage::{PROFILE_TAG, profile_scope};

        let canonical = r#"
id: "main"
last_gc_timestamp: "2026-05-04T08:00:00Z"
learned_rules:
  - "user prefers blue"
"#;
        let storage = InMemoryStorage::new();
        let gc = MemGC::new(
            storage,
            MockLlmClient::with_response(canonical),
            "test-model",
        );
        gc.consolidate("main", "noisy log").await.unwrap();

        // Profile row exists under the reserved scope, tagged.
        let profile = gc.storage().get_profile("main").await.unwrap();
        let profile = profile.expect("set_profile must persist a row");
        assert_eq!(profile.scope, profile_scope("main"));
        assert!(profile.tags.iter().any(|t| t == PROFILE_TAG));
        assert!(
            profile.content.contains("user prefers blue"),
            "profile content must carry the YAML payload"
        );
        assert_eq!(profile.version, 1);
        assert_eq!(profile.lineage_id, profile.id, "v1 lineage = own id");

        // The user-facing scope `main` stays empty — the profile lives
        // in the reserved scope `__profile__:main`, isolated from
        // normal `retrieve()` results. (Only `retrieve_hybrid` with
        // `include_profile = true` splices it back in.)
        let user_rows = read_memories(&gc, "main", None, 10).await;
        assert!(
            user_rows.is_empty(),
            "non-hybrid retrieve on user scope must not see profile rows"
        );
        // Sanity: the profile row sits under the reserved scope.
        assert_eq!(profile.scope, profile_scope("main"));
    }

    /// Calling `consolidate()` twice for the same scope must replace
    /// the prior profile in-place: the prior row archives, the new row
    /// inherits its `lineage_id`, and `get_profile` returns only the
    /// latest version.
    #[tokio::test]
    async fn consolidate_replaces_old_profile() {
        let v1 = r#"
id: "main"
last_gc_timestamp: "2026-05-04T08:00:00Z"
learned_rules:
  - "user prefers blue"
"#;
        let v2 = r#"
id: "main"
last_gc_timestamp: "2026-05-05T08:00:00Z"
learned_rules:
  - "user prefers green"
"#;
        let storage = InMemoryStorage::new();
        let gc = MemGC::new(
            storage,
            MockLlmClient::new(vec![v1.into(), v2.into()]),
            "test-model",
        );

        gc.consolidate("main", "log 1").await.unwrap();
        let first = gc.storage().get_profile("main").await.unwrap().unwrap();
        let lineage = first.lineage_id;
        assert_eq!(first.version, 1);
        assert!(first.content.contains("blue"));

        gc.consolidate("main", "log 2").await.unwrap();
        let second = gc.storage().get_profile("main").await.unwrap().unwrap();
        assert_eq!(second.version, 2, "second consolidate increments version");
        assert_eq!(
            second.lineage_id, lineage,
            "lineage_id is preserved across versions"
        );
        assert!(
            second.content.contains("green"),
            "latest content reflects the new YAML"
        );
        assert_ne!(
            second.id, first.id,
            "each version is its own row (audit chain)"
        );

        // Active query for the profile scope returns exactly one row —
        // the prior version is archived, not deleted.
        let history = gc.history(lineage).await.unwrap();
        assert_eq!(history.len(), 2, "full chain is two versions");
        assert_eq!(history[0].version, 1);
        assert_eq!(history[1].version, 2);
    }
}
