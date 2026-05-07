//! Storage layer — durable persistence for `Memory` rows.
//!
//! Q4 / Q4b locked: AgentGC manages its own table inside the user's chosen
//! database (SQLite or Postgres). The trait below is the contract every
//! adapter must satisfy.
//!
//! ## Adapters
//!
//! - [`InMemoryStorage`] — process-local, for tests and quick demos.
//! - [`SqliteStorage`] — local file or in-memory SQLite (auto-migrating).
//! - [`PostgresStorage`] — production with pgvector, auto-creates the schema on
//!   `open()` (M8b-C).
//!
//! ## Same-id semantics
//!
//! `save()` is **upsert**: writing a `Memory` whose id already exists
//! replaces the existing row. Adapters needing different semantics (raise
//! on conflict, merge) must override and document.

use crate::memory::{Memory, Query, ScoreWeights};
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

pub mod in_memory;
pub mod postgres;
pub mod sqlite;
pub use in_memory::InMemoryStorage;
pub use postgres::PostgresStorage;
pub use sqlite::SqliteStorage;

#[cfg(test)]
pub(crate) mod contract;

/// Errors produced by storage backends.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// The storage backend reported an error (DB connection, serialization,
    /// migration, etc.). The inner string is for logging only — match on
    /// the variant, not the message.
    #[error("storage backend error: {0}")]
    Backend(String),
}

/// Convenience alias for `Result<T, StorageError>`.
pub type Result<T> = std::result::Result<T, StorageError>;

/// Scope-prefix marker for the per-scope persistent profile row written by
/// [`Storage::set_profile`] and read by [`Storage::get_profile`].
///
/// Letta-style "core memory": one mutable rolling-summary row per scope
/// that the agent rewrites on every `consolidate()` and that the
/// retrieve path injects at rank 1 (see
/// `RetrieveConfig::include_profile`). Storing it under a reserved
/// scope prefix keeps it out of normal `retrieve()` results — callers
/// querying `scope="user:alice"` don't see the row living at
/// `scope="__profile__:user:alice"` unless they ask for it explicitly
/// via the profile-aware path.
pub const PROFILE_SCOPE_PREFIX: &str = "__profile__:";

/// Tag stamped on every row [`Storage::set_profile`] writes. Lets callers
/// distinguish profile rows from other memories at a glance and gives the
/// future scored sweep a hook for special-casing them.
pub const PROFILE_TAG: &str = "agentgc/profile";

/// Build the reserved profile scope key for a caller-facing scope. Used by
/// both [`Storage::set_profile`] and [`Storage::get_profile`] so the
/// translation lives in exactly one place — adapters never reproduce it.
pub fn profile_scope(scope: &str) -> String {
    format!("{PROFILE_SCOPE_PREFIX}{scope}")
}

/// Knobs for [`Storage::sweep`] — the periodic GC pass that decides
/// which memories survive based on a 6-component weighted score.
///
/// **M7b — sweep is score-based, not phase-based.** Each row's
/// [`Memory::score`] is computed under the supplied `weights` and
/// `half_life`, then deleted if it falls at or below
/// `survival_threshold`. TTL-expired rows are deleted unconditionally
/// when `enforce_ttl` is true. The fetch + score + delete cycle runs
/// inside a single transaction (Q6 ADR locks Option B).
///
/// [`Memory::score`]: crate::memory::Memory::score
#[derive(Debug, Clone)]
pub struct SweepConfig {
    /// Per-component weights for [`Memory::score`]. Defaults sum to
    /// 1.0, so `survival_threshold` is directly interpretable as a
    /// fraction of theoretical max score.
    ///
    /// [`Memory::score`]: crate::memory::Memory::score
    pub weights: ScoreWeights,
    /// Half-life for the recency component. Defaults to 14 days,
    /// matching openclaw's `DEFAULT_RECENCY_HALF_LIFE_DAYS`.
    pub half_life: Duration,
    /// Rows scoring at or below this threshold are deleted. Defaults
    /// to 0.05 — a freshly-extracted memory with no recalls scores
    /// ~0.30 (relevance 0.5 × 0.30 + recency 1.0 × 0.15), well above
    /// the threshold.
    pub survival_threshold: f64,
    /// When `true`, rows whose TTL has elapsed are deleted regardless
    /// of score. TTL is a hard contract (caller said "this dies in
    /// N seconds"); score-based collection is policy.
    pub enforce_ttl: bool,
}

impl Default for SweepConfig {
    fn default() -> Self {
        Self {
            weights: ScoreWeights::default(),
            half_life: Duration::days(14),
            survival_threshold: 0.05,
            enforce_ttl: true,
        }
    }
}

/// What [`Storage::dry_sweep`] would do to a row if `sweep` were
/// called now under the same `SweepConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepAction {
    /// The row's score is above `survival_threshold` and its TTL (if
    /// any) has not elapsed — sweep would leave it in place.
    KeepActive,
    /// The row's score fell at or below `survival_threshold`. Sweep
    /// would delete it.
    Collect,
    /// The row's TTL has elapsed and `enforce_ttl` is `true`. Sweep
    /// would delete it regardless of score.
    Expire,
}

/// One per-row result from [`Storage::dry_sweep`]. Powers the UI's
/// sweep-preview view (UI-D) — operators see *what* would be
/// collected and *why* before flipping the trigger on the real sweep.
#[derive(Debug, Clone)]
pub struct DrySweepRow {
    /// The full row. Cloned out of storage so the UI can render
    /// content + tags + lineage without a second fetch.
    pub memory: Memory,
    /// The aggregate sweep score under the supplied `SweepConfig`.
    pub score: f64,
    /// Per-component breakdown — same six components
    /// `Memory::score_breakdown` returns. Powers the UI's bar chart.
    pub component_breakdown: crate::memory::ScoreBreakdown,
    /// What the actual `sweep()` would do to this row.
    pub action: SweepAction,
}

/// Counts returned from a [`Storage::sweep`] call.
///
/// `scanned − expired − collected = survivors`, useful for telemetry
/// (sweep efficiency, survival ratio) without a second query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SweepStats {
    /// Total rows visited by the sweep (i.e. all rows in the storage
    /// at the time `sweep()` ran).
    pub scanned: u64,
    /// Rows deleted because their TTL had elapsed.
    pub expired: u64,
    /// Rows deleted because their score fell at or below
    /// `survival_threshold`.
    pub collected: u64,
}

/// The contract every storage adapter must satisfy.
///
/// All methods are async — even in-memory adapters use `async fn` so the
/// public surface is uniform across backends. Native AFIT (Async Fn In
/// Trait, stable since Rust 1.75) means no `async-trait` macro overhead.
pub trait Storage: Send + Sync {
    /// Insert or update a memory. Same-id calls replace the existing row.
    fn save(&self, memory: Memory) -> impl Future<Output = Result<()>> + Send;

    /// Find memories matching the query. Returns up to `query.limit`
    /// results, starting at `query.offset`, sorted by importance descending
    /// then by recency (created_at descending) as the tiebreaker.
    fn query(&self, query: &Query) -> impl Future<Output = Result<Vec<Memory>>> + Send;

    /// Delete a memory by id. Mirrors SQL `DELETE WHERE id=?` semantics:
    /// deleting a non-existent id is **not** an error, it's a no-op.
    fn delete(&self, id: Uuid) -> impl Future<Output = Result<()>> + Send;

    /// Update `last_accessed` for a memory. Used by `retrieve()` (M4) to
    /// record recall frequency — the OpenClaw-style promotion signal that
    /// the future `PromotedMemory` tier (Q2 doc) will use to decide what
    /// graduates from short-term to long-term memory.
    ///
    /// Default impl is a no-op so adapters can opt in incrementally.
    /// SQL adapters should override with a targeted `UPDATE last_accessed
    /// = ? WHERE id = ?` rather than a full upsert. Touching a
    /// non-existent id is a no-op, not an error (matches SQL UPDATE
    /// semantics).
    fn touch(&self, id: Uuid, at: DateTime<Utc>) -> impl Future<Output = Result<()>> + Send {
        let _ = (id, at);
        async move { Ok(()) }
    }

    /// Save many memories. Default is sequential — adapters with bulk-write
    /// capabilities (e.g. Postgres `COPY` or multi-value `INSERT`) should
    /// override for performance.
    fn batch_save(&self, memories: Vec<Memory>) -> impl Future<Output = Result<()>> + Send {
        async move {
            for m in memories {
                self.save(m).await?;
            }
            Ok(())
        }
    }

    /// Delete many memories by id. Default is sequential.
    fn batch_delete(&self, ids: Vec<Uuid>) -> impl Future<Output = Result<()>> + Send {
        async move {
            for id in ids {
                self.delete(id).await?;
            }
            Ok(())
        }
    }

    /// Mark a memory as archived. Archived rows stay in storage (the
    /// audit guarantee) but are excluded from default `query`,
    /// `find_by_hash`, and `sweep` operations. Use [`history`] to walk
    /// the version chain including archived rows.
    ///
    /// Archiving a non-existent id is a no-op (matches SQL UPDATE
    /// semantics — same shape as `delete`/`touch`). Archiving an
    /// already-archived row is also a no-op.
    ///
    /// [`history`]: Self::history
    fn archive(&self, id: Uuid) -> impl Future<Output = Result<()>> + Send;

    /// Return every version of a memory's lineage chain, ordered by
    /// `version` ascending. Includes Active *and* Archived rows so
    /// audit / rollback flows have a complete picture. Deleted rows
    /// are also included (they're tombstones, not gone).
    ///
    /// Returns an empty `Vec` when no row matches the lineage_id.
    fn history(&self, lineage_id: Uuid) -> impl Future<Output = Result<Vec<Memory>>> + Send;

    /// Look up a memory by its `content_hash` within a scope. Returns
    /// `Ok(Some(memory))` on hit, `Ok(None)` on miss. Powers the M8a
    /// dedup path in `extract()` — call this before writing to avoid
    /// creating a verbatim duplicate row.
    ///
    /// Default impl uses `query` + filter, which is `O(n)` per lookup
    /// — fine for the in-memory adapter and small SQLite databases.
    /// Adapters with an indexed lookup (the SQLite adapter has a
    /// `UNIQUE(scope, content_hash)` index) should override.
    fn find_by_hash(
        &self,
        scope: &str,
        hash: &str,
    ) -> impl Future<Output = Result<Option<Memory>>> + Send {
        let scope = scope.to_string();
        let hash = hash.to_string();
        async move {
            let q = Query {
                scope,
                limit: usize::MAX,
                offset: 0,
                tags: Vec::new(),
                text: None,
                vector: None,
                include_archived: false,
                session_date_after: None,
                session_date_before: None,
            };
            let rows = self.query(&q).await?;
            Ok(rows.into_iter().find(|m| m.content_hash == hash))
        }
    }

    /// Idempotently store a per-scope profile row — Letta-style "core
    /// memory": one rolling-summary row per scope, rewritten in place
    /// every time `consolidate()` runs.
    ///
    /// Behaviour:
    /// - Looks up an existing profile via [`get_profile`].
    /// - If found, archives the prior row (preserving the audit chain)
    ///   and saves a new row with `version = old.version + 1` and the
    ///   inherited `lineage_id`.
    /// - If absent, saves a fresh row at version 1.
    /// - Profile rows live under [`profile_scope`]`(scope)` and carry
    ///   the [`PROFILE_TAG`] tag, so they never co-mingle with normal
    ///   memories in a `retrieve(scope, …)` call.
    ///
    /// Default impl is built on the existing `query` / `archive` /
    /// `save` primitives so every adapter inherits it for free; bespoke
    /// adapters with a faster path may override.
    ///
    /// `content` is the YAML state document (or any caller-chosen
    /// payload) to store as the durable profile.
    ///
    /// [`get_profile`]: Self::get_profile
    fn set_profile(
        &self,
        scope: &str,
        content: &str,
    ) -> impl Future<Output = Result<Memory>> + Send {
        let scope = scope.to_string();
        let content = content.to_string();
        async move {
            let storage_scope = profile_scope(&scope);

            // Read the existing profile (if any) so we can chain
            // version + lineage_id and archive the prior row. We use
            // the public `query` path with an Active-only filter so
            // accidental Archived rows from prior versions are ignored.
            let existing = self.get_profile(&scope).await?;

            let (version, lineage_id) = match &existing {
                Some(prior) => (prior.version.saturating_add(1), prior.lineage_id),
                None => (1, Uuid::nil()), // patched below from row.id
            };

            let mut next = Memory::new(&storage_scope, content);
            next.tags.push(PROFILE_TAG.to_string());
            next.version = version;
            next.lineage_id = if lineage_id == Uuid::nil() {
                next.id
            } else {
                lineage_id
            };
            // Profile rows are pinned context — boost importance so any
            // policy that scores against `relevance` keeps them around.
            next.importance = 1.0;

            if let Some(prior) = existing {
                self.archive(prior.id).await?;
            }
            self.save(next.clone()).await?;
            Ok(next)
        }
    }

    /// Read the most-recent active profile row for `scope`. Returns
    /// `None` when no profile has ever been written.
    ///
    /// Default impl uses the public `query` path filtered to the
    /// reserved profile scope, picking the row with the highest
    /// `version`. Adapters that benefit from an indexed point lookup
    /// may override.
    fn get_profile(
        &self,
        scope: &str,
    ) -> impl Future<Output = Result<Option<Memory>>> + Send {
        let scope = scope.to_string();
        async move {
            let storage_scope = profile_scope(&scope);
            let q = Query {
                scope: storage_scope,
                limit: usize::MAX,
                offset: 0,
                tags: Vec::new(),
                text: None,
                vector: None,
                include_archived: false,
                session_date_after: None,
                session_date_before: None,
            };
            let mut rows = self.query(&q).await?;
            // `query` sorts by importance / created_at; for profiles we
            // want the highest `version`. Cheap to sort here — there is
            // never more than one Active row per profile lineage.
            rows.sort_by_key(|m| std::cmp::Reverse(m.version));
            Ok(rows.into_iter().next())
        }
    }

    /// Apply one GC pass: TTL-expire rows whose deadline has elapsed,
    /// then delete rows whose [`Memory::score`] falls at or below
    /// `config.survival_threshold`. See [`SweepConfig`] for the
    /// score-based contract.
    ///
    /// This is the operation that backs the README's "memory decay"
    /// claim — without it, the recall-signal fields are just numbers
    /// that nobody acts on.
    ///
    /// [`Memory::score`]: crate::memory::Memory::score
    fn sweep(&self, config: &SweepConfig) -> impl Future<Output = Result<SweepStats>> + Send;

    /// Append one audit-log entry to the persistent operational
    /// log. Called by `AgentGC` after every public handle method
    /// returns; the in-memory ring buffer on the handle is mirrored
    /// to disk through this method when the caller has opted in via
    /// `with_persistent_audit_log()`.
    ///
    /// The default impl is a no-op so adapters can opt in
    /// incrementally. SQLite + Postgres override with an INSERT into
    /// `agentgc_audit_log`. The payload is small (~80-120 bytes per
    /// row); millions of entries fit comfortably even on a small
    /// SQLite file.
    fn append_audit(
        &self,
        entry: &crate::agent::AuditEntry,
    ) -> impl Future<Output = Result<()>> + Send {
        let _ = entry;
        async move { Ok(()) }
    }

    /// Read back the most recent `limit` audit entries, newest first.
    /// Default impl returns an empty `Vec`. UI consumers paginate via
    /// the `before_at_ms` cursor when they need more than one page.
    fn audit_log(
        &self,
        limit: usize,
        before_at_ms: Option<i64>,
    ) -> impl Future<Output = Result<Vec<crate::agent::AuditEntry>>> + Send {
        let _ = (limit, before_at_ms);
        async move { Ok(Vec::new()) }
    }

    /// Score every active row under `config` and return what
    /// [`sweep`] would do to each — without actually deleting
    /// anything. The contract:
    ///
    /// ```text
    /// dry_sweep(cfg).iter().filter(|r| r.action != KeepActive).count()
    ///   == sweep(cfg).expired + sweep(cfg).collected
    /// ```
    ///
    /// is locked by a contract test.
    ///
    /// Adapters MUST override this — the default returns an empty
    /// `Vec` because the existing trait surface has no "iterate every
    /// active row across scopes" primitive. Each adapter fetches
    /// directly from its underlying store (the same SELECT `sweep`
    /// uses) and applies the same scoring code path so the
    /// classification matches `sweep` byte-for-byte.
    ///
    /// Powers the UI's sweep-preview view: operators preview the
    /// effect of a sweep config before running the real thing.
    ///
    /// [`sweep`]: Self::sweep
    fn dry_sweep(
        &self,
        config: &SweepConfig,
    ) -> impl Future<Output = Result<Vec<DrySweepRow>>> + Send {
        let _ = config;
        async move { Ok(Vec::new()) }
    }

    /// Vector similarity search. Return up to `limit` rows whose
    /// `embedding` is closest (by cosine similarity) to `vector`,
    /// paired with their cosine *similarity* in `[0, 1]` (not
    /// distance). Result is sorted by similarity descending.
    /// Memories with no embedding, or in a different scope, are
    /// excluded.
    ///
    /// **Default impl returns an empty `Vec`.** Adapters that lack
    /// native vector indexes (e.g. SQLite, InMemory) opt out by
    /// inheriting this default — the M8b-E hybrid recall path treats
    /// "no vector results" as "fall back to the lexical channel only."
    /// `PostgresStorage` overrides with native pgvector cosine.
    fn search_by_embedding(
        &self,
        scope: &str,
        vector: &[f32],
        limit: usize,
    ) -> impl Future<Output = Result<Vec<(Memory, f64)>>> + Send {
        let _ = (scope, vector, limit);
        async move { Ok(Vec::new()) }
    }

    /// Lexical relevance search. Return up to `limit` rows that
    /// match `text` via BM25, paired with their raw BM25 score (a
    /// non-negative real, *not* normalized — the caller can apply
    /// [`bm25::bm25_sigmoid`] to map into `[0, 1]` for hybrid
    /// scoring). Result is sorted by score descending; rows with a
    /// zero score are dropped.
    ///
    /// **Default impl runs in-process BM25 over `query()` results.**
    /// Cheap for the per-scope corpus sizes AgentGC targets (10k-100k
    /// rows); Postgres-side overrides with native FTS land in M8b-G
    /// when the quality gate quantifies whether the in-process path
    /// is the bottleneck.
    ///
    /// Empty `text` returns an empty `Vec` — there's nothing to
    /// match against, and BM25 against zero query tokens is 0.
    ///
    /// [`bm25::bm25_sigmoid`]: crate::retrieve::bm25::bm25_sigmoid
    fn search_by_text(
        &self,
        scope: &str,
        text: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<(Memory, f64)>>> + Send {
        let scope = scope.to_string();
        let text = text.to_string();
        async move {
            let q_tokens = crate::retrieve::bm25::tokenize(&text);
            if q_tokens.is_empty() {
                return Ok(Vec::new());
            }
            let q_refs: Vec<&str> = q_tokens.iter().map(String::as_str).collect();

            // Pull every active row in scope. With per-scope corpora
            // in the 10k-100k range, this is fine; the override path
            // is what handles larger.
            let candidates = self
                .query(&Query {
                    scope,
                    limit: usize::MAX,
                    offset: 0,
                    tags: Vec::new(),
                    text: None,
                    vector: None,
                    include_archived: false,
                    session_date_after: None,
                    session_date_before: None,
                })
                .await?;

            let stats = crate::retrieve::bm25::CorpusStats::from_memories(&candidates);
            let scorer = crate::retrieve::bm25::Bm25Scorer::default();

            let mut scored: Vec<(Memory, f64)> = candidates
                .into_iter()
                .filter_map(|m| {
                    let s = scorer.score(&q_refs, &m, &stats);
                    if s > 0.0 { Some((m, s)) } else { None }
                })
                .collect();

            // `total_cmp` keeps NaN-resistant ordering — same defense
            // as `filter_sort_paginate` uses for `importance`.
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            scored.truncate(limit);
            Ok(scored)
        }
    }
}

/// True when `m` has a TTL that has elapsed at `now`. Shared by both
/// adapters so the boundary semantics (`now >= deadline`) live in one
/// place. Mirrors the existing `expired` test contract: a row created
/// at `t` with `ttl_seconds = s` is expired at exactly `t + s · 1000` ms.
pub(crate) fn is_ttl_expired(m: &Memory, now: DateTime<Utc>) -> bool {
    m.ttl_seconds.is_some_and(|s| {
        let deadline = m.created_at + Duration::seconds(s);
        now >= deadline
    })
}

/// Score `m` and decide what `sweep()` would do to it. Returns a
/// `(score, breakdown, action)` triple ready to drop into a
/// `DrySweepRow`. Adapters use this to keep `dry_sweep` and `sweep`
/// classification byte-for-byte identical.
pub(crate) fn classify_for_sweep(
    m: &Memory,
    config: &SweepConfig,
    now: DateTime<Utc>,
) -> (f64, crate::memory::ScoreBreakdown, SweepAction) {
    let breakdown = m.score_breakdown(now, &config.weights, config.half_life, None);
    let score = breakdown.weighted_total(&config.weights);
    let action = if config.enforce_ttl && is_ttl_expired(m, now) {
        SweepAction::Expire
    } else if score <= config.survival_threshold {
        SweepAction::Collect
    } else {
        SweepAction::KeepActive
    };
    (score, breakdown, action)
}

/// Apply the post-fetch filter, sort, and pagination contract that every
/// adapter must obey. Both `InMemoryStorage::query` and `SqliteStorage::query`
/// fetch rows by `scope` from their respective backends, then call this
/// helper to apply `tags`, `text`, sort order, and limit/offset uniformly.
///
/// Centralizing this here is what makes the contract test suite meaningful:
/// every adapter producing the same outputs for the same inputs is a
/// downstream consequence of sharing this function.
pub(crate) fn filter_sort_paginate(memories: Vec<Memory>, query: &Query) -> Vec<Memory> {
    // Tokenize the needle so multi-word queries don't require an exact
    // substring match on the full phrase. The previous behavior (single
    // `contains` on the whole lowercased query) tanked recall —
    // "Caroline LGBTQ" only matched memories with that literal phrase,
    // missing every memory that mentioned them separately. Now we keep
    // any memory whose content contains AT LEAST ONE query token (>=2
    // chars), and rank by token-overlap count so memories matching more
    // tokens float to the top within the importance/recency tiebreaker.
    //
    // This is OR-match with overlap-count ranking — coarse but a
    // dramatic improvement on the prior substring-of-full behavior.
    // Hybrid recall (BM25 + vector) lives in retrieve::retrieve_hybrid;
    // this function is the lexical-only fallback every backend shares.
    let needle_tokens: Option<Vec<String>> = query.text.as_deref().map(|t| {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 2)
            .map(String::from)
            .collect()
    });

    let token_match_count = |content_lower: &str, tokens: &[String]| -> usize {
        tokens
            .iter()
            .filter(|tok| content_lower.contains(tok.as_str()))
            .count()
    };

    // Phase 3 — structured date-range filter. When either bound is
    // `Some`, rows with `session_date = None` are excluded: a query
    // for "events in January 2023" can't be satisfied by an unstamped
    // row. Both bounds use half-open semantics (inclusive lower,
    // exclusive upper) to compose cleanly into month/year buckets.
    let bounds_active = query.session_date_after.is_some() || query.session_date_before.is_some();

    let mut scored: Vec<(usize, Memory)> = memories
        .into_iter()
        .filter(|m| query.tags.is_empty() || query.tags.iter().any(|t| m.tags.contains(t)))
        .filter(|m| {
            if !bounds_active {
                return true;
            }
            let Some(at) = m.session_date else {
                return false;
            };
            if let Some(after) = query.session_date_after
                && at < after
            {
                return false;
            }
            if let Some(before) = query.session_date_before
                && at >= before
            {
                return false;
            }
            true
        })
        .filter_map(|m| match &needle_tokens {
            None => Some((0, m)),
            Some(tokens) if tokens.is_empty() => Some((0, m)),
            Some(tokens) => {
                let n = token_match_count(&m.content.to_lowercase(), tokens);
                if n == 0 { None } else { Some((n, m)) }
            }
        })
        .collect();

    // `total_cmp` gives a deterministic order even for NaN / infinity —
    // see `Memory::with_importance` for the construction-time clamp that
    // prevents these in normal use. Token-overlap takes priority when a
    // text query is supplied; otherwise the order matches the prior
    // importance + recency contract exactly.
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0) // token-overlap count, higher first
            .then_with(|| b.1.importance.total_cmp(&a.1.importance))
            .then_with(|| b.1.created_at.cmp(&a.1.created_at))
    });

    scored
        .into_iter()
        .map(|(_, m)| m)
        .skip(query.offset)
        .take(query.limit)
        .collect()
}
