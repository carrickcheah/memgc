//! Atomic facts that the agent saves and retrieves.
//!
//! `Memory` rows are persisted in the user's storage backend (SQLite or
//! Postgres). `extract()` writes them; `retrieve()` queries them. They are
//! the durable truth layer, distinct from `AgentState` (the snapshot — see
//! `schema.rs`), which is generated fresh by `consolidate()` and never
//! persisted.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// FIFO cap for `Memory::query_hashes`. Borrowed verbatim from openclaw
/// `short-term-promotion.ts:22-23` — 32 distinct query hashes is the
/// diversity-component window for the future scored sweep (M7b).
pub const MAX_QUERY_HASHES: usize = 32;

/// FIFO cap for `Memory::recall_days`. Borrowed verbatim from openclaw
/// `short-term-promotion.ts:22-23` — 16 days is the consolidation /
/// spaced-repetition window. Rolling 16-day signal is enough resolution
/// because the score saturates as the array fills.
pub const MAX_RECALL_DAYS: usize = 16;

/// Lifecycle status for a [`Memory`] row. Powers the M8a auditable-
/// memory contract: updates archive-not-delete, so a memory's full
/// version history stays inspectable. The default `Storage::query`
/// returns only `Active` rows; pass `Query::include_archived = true`
/// to see archived versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryStatus {
    /// The current, retrievable version. Default for new rows. At most
    /// one `Active` row per `lineage_id` is enforced by a partial
    /// unique index in SQLite.
    Active,
    /// A superseded prior version. Excluded from default queries and
    /// from `Storage::sweep`, but preserved on disk for audit / rollback.
    Archived,
    /// Soft-deleted. Caller has indicated this row should be treated
    /// as gone. Reserved for future use; currently produced only when
    /// a caller explicitly sets it via `Memory::with_status`.
    Deleted,
}

impl MemoryStatus {
    /// Lower-case wire form used by SQLite TEXT columns and JSON.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
            Self::Deleted => "deleted",
        }
    }
}

/// Parse failure for [`MemoryStatus::from_wire`].
#[derive(Debug, thiserror::Error)]
#[error("unknown memory status: {0}")]
pub struct InvalidMemoryStatus(pub String);

impl std::str::FromStr for MemoryStatus {
    type Err = InvalidMemoryStatus;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "active" => Ok(Self::Active),
            "archived" => Ok(Self::Archived),
            "deleted" => Ok(Self::Deleted),
            other => Err(InvalidMemoryStatus(other.to_string())),
        }
    }
}

/// Diversity component normalizer. A row with this many distinct query
/// hashes saturates the diversity component; more hashes don't raise
/// the score further. Borrowed from openclaw `short-term-promotion.ts`
/// (`contextDiversity / 5` in their formula). Smaller than
/// [`MAX_QUERY_HASHES`] because the storage cap is "how many do we
/// remember" and this is "how many do we need to count as diverse."
pub const DIVERSITY_SATURATION: f64 = 5.0;

/// Conceptual component normalizer. Number of tags that saturates the
/// conceptual component. From openclaw `conceptTags.length / 6`.
pub const CONCEPTUAL_SATURATION: f64 = 6.0;

/// Frequency component normalizer. The log1p mapping
/// `ln(1 + recall_count) / ln(1 + 10)` saturates near recall_count = 10.
const FREQUENCY_SATURATION: f64 = 10.0;

/// Per-component weights for [`Memory::score`]. Defaults match openclaw
/// `short-term-promotion.ts:43-50` — these were the production values
/// when the M7b plan was authored. Sum of defaults = 1.0, so a "perfect"
/// row (all components saturate) scores exactly 1.0; this makes the
/// `survival_threshold` directly interpretable as a fraction of theoretical max.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreWeights {
    /// How many times this row was retrieved. Saturates at 10 recalls.
    pub frequency: f64,
    /// How "important" the row was at extract time. Caller-set via
    /// `Memory::with_importance` or directly. Already in [0, 1].
    pub relevance: f64,
    /// How many *distinct* contexts have asked for this row.
    /// Saturates at 5 distinct query hashes.
    pub diversity: f64,
    /// How recently the row was touched. Half-life decay.
    pub recency: f64,
    /// Spaced-repetition proxy: more distinct days = stronger memory.
    /// Saturates at [`MAX_RECALL_DAYS`].
    pub consolidation: f64,
    /// Tag coverage. Saturates at 6 tags.
    pub conceptual: f64,
}

impl Default for ScoreWeights {
    fn default() -> Self {
        Self {
            frequency: 0.24,
            relevance: 0.30,
            diversity: 0.15,
            recency: 0.15,
            consolidation: 0.10,
            conceptual: 0.06,
        }
    }
}

/// One atomic memory row. Q4 / Q4b locked the field set; field types here
/// are deliberately storage-agnostic — the SQLite and Postgres adapters
/// each map them to the right native types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: Uuid,
    pub scope: String,
    pub content: String,
    pub importance: f64,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub last_accessed: Option<DateTime<Utc>>,
    pub ttl_seconds: Option<i64>,
    pub embedding: Option<Vec<f32>>,
    pub metadata: serde_json::Value,
    /// Recall-signal counter. Incremented every time `retrieve()` returns
    /// this row. Wired up in M7a phase 2; until then this stays at 0.
    /// Powers the `frequency` component of the future scored sweep (M7b).
    pub recall_count: u32,
    /// FIFO ring (cap [`MAX_QUERY_HASHES`]) of distinct query-text hashes
    /// that retrieved this row. Powers the `diversity` score component
    /// (how many *different* contexts asked for this memory).
    pub query_hashes: Vec<String>,
    /// FIFO ring (cap [`MAX_RECALL_DAYS`]) of distinct ISO dates this row
    /// was recalled on. Powers the `consolidation` (spaced-repetition)
    /// score component. Date-only granularity is intentional: multiple
    /// recalls in one day collapse to one entry.
    pub recall_days: Vec<NaiveDate>,
    /// SHA-1 of `content`, hex-encoded (40 chars). Powers the M8a
    /// dedup path: `extract()` checks this against the storage's
    /// `find_by_hash` index before writing, so identical content within
    /// a scope never produces two rows. The SQLite adapter enforces
    /// this with a `UNIQUE(scope, content_hash)` index so dedup is
    /// race-safe under concurrent writers.
    pub content_hash: String,
    /// Lifecycle marker. Defaults to [`MemoryStatus::Active`]. The
    /// default `Storage::query` returns only `Active` rows; archived
    /// versions are preserved for audit but invisible to retrieval.
    pub status: MemoryStatus,
    /// Monotonic version within a [`lineage_id`] chain. Starts at 1
    /// for a fresh memory; updates produce a new row at version + 1.
    ///
    /// [`lineage_id`]: Self::lineage_id
    pub version: u32,
    /// Identifier shared across all versions of a memory's history.
    /// For a brand-new memory, defaults to the row's own `id` — the
    /// chain has length 1. When an update produces a new row, the new
    /// row inherits the original lineage_id; the prior row keeps its
    /// own id but flips `status` to `Archived`.
    pub lineage_id: Uuid,
    /// Optional structured timestamp of the *event* the memory describes
    /// (Phase 3 of the LoCoMo lift). Distinct from `created_at` (which
    /// is when the row was written): `session_date` is the in-world
    /// time the agent observed the fact. Powers SQL-side date-range
    /// filters via [`Query::session_date_after`] /
    /// [`Query::session_date_before`] so temporal questions like
    /// "what happened in January 2023?" can use indexed range scans
    /// instead of substring search across content.
    ///
    /// Backwards-compat: defaults to `None` for legacy rows. The
    /// migration adds a nullable column; older callers that don't pass
    /// a timestamp simply leave the field unset, and the date-range
    /// filter excludes `None`-valued rows from a bounded query.
    ///
    /// [`Query::session_date_after`]: Query::session_date_after
    /// [`Query::session_date_before`]: Query::session_date_before
    pub session_date: Option<DateTime<Utc>>,
}

impl Memory {
    /// Build a fresh memory with sensible defaults: a new v7 UUID, current
    /// timestamp, importance 0.5, no tags, no embedding, **empty-object**
    /// metadata.
    ///
    /// `metadata` defaults to `{}` (not `null`) to match the Q4 schema
    /// default `'{}'`. M3/M4 code that calls `metadata.as_object_mut()`
    /// to attach extension fields must succeed by default.
    pub fn new(scope: impl Into<String>, content: impl Into<String>) -> Self {
        let content = content.into();
        let content_hash = Self::compute_hash(&content);
        let id = Uuid::now_v7();
        Self {
            id,
            scope: scope.into(),
            content,
            importance: 0.5,
            tags: Vec::new(),
            created_at: Utc::now(),
            last_accessed: None,
            ttl_seconds: None,
            embedding: None,
            metadata: serde_json::Value::Object(serde_json::Map::new()),
            recall_count: 0,
            query_hashes: Vec::new(),
            recall_days: Vec::new(),
            content_hash,
            status: MemoryStatus::Active,
            version: 1,
            lineage_id: id, // own row is the start of its lineage
            session_date: None,
        }
    }

    /// Set [`Memory::session_date`] to the timestamp of the in-world
    /// event this memory describes. Builder-style helper so callers can
    /// chain `Memory::new(...).with_session_date(ts)` cleanly.
    pub fn with_session_date(mut self, at: DateTime<Utc>) -> Self {
        self.session_date = Some(at);
        self
    }

    /// Canonical SHA-1 of a content string, lower-case hex (40 chars).
    /// Used for the M8a dedup path: a Memory's `content_hash` is
    /// computed via this function so any caller can reproduce the
    /// lookup key without knowing internal implementation details.
    pub fn compute_hash(content: &str) -> String {
        use sha1::{Digest, Sha1};
        hex::encode(Sha1::digest(content.as_bytes()))
    }

    /// Set `importance`, clamped to `[0.0, 1.0]`. NaN falls back to the
    /// default of `0.5`.
    ///
    /// Use this in preference to direct field assignment — it guards
    /// against out-of-range or NaN LLM outputs that would otherwise
    /// scramble the storage sort order. The storage layer also defends
    /// against rogue values via `f64::total_cmp`, but this is the
    /// boundary where they should be rejected.
    pub fn with_importance(mut self, v: f64) -> Self {
        self.importance = if v.is_nan() { 0.5 } else { v.clamp(0.0, 1.0) };
        self
    }

    /// Compute the 6-component sweep score for this memory. Each
    /// component is normalized to `[0, 1]`, multiplied by its weight,
    /// and summed. With default weights summing to 1.0, the maximum
    /// theoretical score is 1.0 (a row in which every component
    /// saturates), so a `survival_threshold` is directly interpretable
    /// as a fraction of theoretical max.
    ///
    /// Borrowed math:
    /// - frequency: `ln(1 + recall_count) / ln(1 + 10)` (openclaw)
    /// - recency: `exp(-ln(2) · age_days / half_life_days)` — exponential
    ///   half-life decay, the same shape every spaced-repetition system
    ///   has used since Ebbinghaus.
    /// - consolidation: `distinct_recall_days / MAX_RECALL_DAYS`,
    ///   capped at 1.0.
    /// - diversity: `distinct_query_hashes / DIVERSITY_SATURATION`, capped.
    /// - conceptual: `tags.len() / CONCEPTUAL_SATURATION`, capped.
    /// - relevance: `importance` (already in [0, 1]).
    ///
    /// `now` is supplied by the caller so tests can pin a clock; in
    /// production the storage adapter passes `Utc::now()`.
    pub fn score(&self, now: DateTime<Utc>, weights: &ScoreWeights, half_life: Duration) -> f64 {
        // No tag-frequency stats → no entity-boost attenuation; the
        // diversity component is the raw query-hash count. This is the
        // pre-M8b-F behavior, kept for callers (and tests) that score
        // rows in isolation without a corpus context.
        self.score_with_corpus(now, weights, half_life, None)
    }

    /// Same as [`Memory::score`] but applies the M8b-F spread-attenuated
    /// entity boost to the `diversity` component.
    ///
    /// **The boost.** For each tag `t` on this row, look up how many
    /// rows in the corpus carry `t` (`n`), then compute
    /// `boost(t) = 1.0 / (1.0 + 0.001 · (n − 1)²)`. High-frequency
    /// tags (`["user"]`, `["agent"]`) approach 0; rare tags
    /// (specific names, IDs) stay near 1. We average the per-tag
    /// boosts and multiply against the existing diversity score. The
    /// formula is borrowed from Mem0's
    /// `vector_db.py` entity-spread attenuation.
    ///
    /// Rows with no tags get a neutral boost of 1.0 (no attenuation).
    /// `tag_freq = None` reproduces [`Memory::score`] exactly.
    pub fn score_with_corpus(
        &self,
        now: DateTime<Utc>,
        weights: &ScoreWeights,
        half_life: Duration,
        tag_freq: Option<&TagFrequency>,
    ) -> f64 {
        let breakdown = self.score_breakdown(now, weights, half_life, tag_freq);
        breakdown.weighted_total(weights)
    }

    /// Per-component score breakdown. Returns the same six components
    /// `score()` aggregates internally, each in `[0, 1]`, before the
    /// per-component `ScoreWeights` are applied. Powers the UI's score
    /// breakdown bar chart (UI-D's "Row inspector" view) and any
    /// caller doing reweighting analysis without re-implementing the
    /// component math.
    ///
    /// The weighted sum is reachable via `breakdown.weighted_total(weights)`
    /// — that's the value `score()` returns. The contract:
    ///
    /// ```text
    /// score(...) == score_breakdown(...).weighted_total(weights)
    /// ```
    ///
    /// is locked by a contract test in this module.
    pub fn score_breakdown(
        &self,
        now: DateTime<Utc>,
        _weights: &ScoreWeights,
        half_life: Duration,
        tag_freq: Option<&TagFrequency>,
    ) -> ScoreBreakdown {
        // log1p saturates near recall_count = 10. Clamp keeps the
        // component normalized in [0, 1].
        let frequency = ((1.0 + f64::from(self.recall_count)).ln()
            / (1.0 + FREQUENCY_SATURATION).ln())
        .min(1.0);

        let relevance = self.importance.clamp(0.0, 1.0);

        let diversity_base = (self.query_hashes.len() as f64 / DIVERSITY_SATURATION).min(1.0);
        let entity_boost = tag_freq.map_or(1.0, |freq| spread_attenuated_boost(&self.tags, freq));
        let diversity = diversity_base * entity_boost;

        // Exponential half-life decay: `exp(-ln(2) · age / half_life)`.
        // `last_accessed` falls back to `created_at` so a never-touched
        // row decays from its birth, not from epoch. `.max(0)` pins
        // recency to 1.0 for tests with future-dated timestamps.
        let last_touch = self.last_accessed.unwrap_or(self.created_at);
        let age_seconds = (now - last_touch).num_seconds().max(0) as f64;
        let half_life_seconds = half_life.num_seconds().max(1) as f64;
        let recency = (-std::f64::consts::LN_2 * age_seconds / half_life_seconds).exp();

        let consolidation = (self.recall_days.len() as f64 / MAX_RECALL_DAYS as f64).min(1.0);

        let conceptual = (self.tags.len() as f64 / CONCEPTUAL_SATURATION).min(1.0);

        ScoreBreakdown {
            frequency,
            relevance,
            diversity,
            recency,
            consolidation,
            conceptual,
        }
    }
}

/// Per-component breakdown of a memory's sweep score. Each field is
/// in `[0, 1]` (modulo float rounding). Multiply pairwise with a
/// `ScoreWeights` to recover the scalar `Memory::score` returns.
///
/// This is the UI-A primitive that powers the score breakdown bar
/// chart in the Row inspector view: the operator sees *why* a row
/// scored high (recency dominated) or low (no recall signal) without
/// having to reverse-engineer the formula.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScoreBreakdown {
    /// Recall-count contribution, log-saturated near recall_count = 10.
    pub frequency: f64,
    /// `Memory::importance`, clamped to `[0, 1]`.
    pub relevance: f64,
    /// Distinct query-hash count, optionally attenuated by tag rarity.
    pub diversity: f64,
    /// Half-life decay since `last_accessed` (or `created_at`).
    pub recency: f64,
    /// Distinct recall-day count, saturated at `MAX_RECALL_DAYS`.
    pub consolidation: f64,
    /// Tag count, saturated at `CONCEPTUAL_SATURATION`.
    pub conceptual: f64,
}

impl ScoreBreakdown {
    /// Weighted sum of the six components. The result equals
    /// `Memory::score(now, weights, half_life)` modulo IEEE-754
    /// rounding (the contract test pins this within `f64::EPSILON`).
    pub fn weighted_total(&self, weights: &ScoreWeights) -> f64 {
        weights.frequency * self.frequency
            + weights.relevance * self.relevance
            + weights.diversity * self.diversity
            + weights.recency * self.recency
            + weights.consolidation * self.consolidation
            + weights.conceptual * self.conceptual
    }
}

/// Aggregated tag occurrence counts across a corpus. Powers
/// [`Memory::score_with_corpus`]'s spread-attenuated entity boost.
///
/// Build once per scoring pass via [`TagFrequency::from_memories`] and
/// share by reference across every per-row call. The counter is a
/// `HashMap<String, usize>`; lookups are amortized O(1).
#[derive(Debug, Clone, Default)]
pub struct TagFrequency {
    counts: HashMap<String, usize>,
}

impl TagFrequency {
    /// Build a frequency table from a slice of memories. Each tag
    /// occurrence on each row contributes 1 to its count — duplicate
    /// tags within a single row are counted once because
    /// [`Memory::tags`] is conventionally unique-per-row, but a duplicate
    /// would be tolerated harmlessly here (the boost just sees a
    /// slightly higher `n`).
    pub fn from_memories(memories: &[Memory]) -> Self {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for m in memories {
            for tag in &m.tags {
                *counts.entry(tag.clone()).or_insert(0) += 1;
            }
        }
        Self { counts }
    }

    /// How many memories carry `tag` in this corpus. Returns 0 for
    /// unknown tags.
    pub fn count(&self, tag: &str) -> usize {
        self.counts.get(tag).copied().unwrap_or(0)
    }
}

/// Per-tag spread attenuation. `boost = 1.0 / (1.0 + 0.001 · (n−1)²)`
/// where `n` is the corpus-wide count of the tag. Saturates rapidly:
///   n = 1   → 1.000  (unique tag, full boost)
///   n = 5   → 0.984
///   n = 32  → 0.512  (≈ half boost)
///   n = 100 → 0.092
///   n ≫ 100 → ~0
///
/// Multi-tag rows take the **average** of per-tag boosts so a row with
/// one rare tag and one common tag gets a middle boost, not the
/// rarest tag's boost. This matches Mem0's reference implementation.
fn spread_attenuated_boost(tags: &[String], freq: &TagFrequency) -> f64 {
    if tags.is_empty() {
        // No tags = no entity signal; neutral boost. The diversity
        // component already encodes "how many distinct contexts hit
        // this row," and a no-tag row's diversity should not be
        // arbitrarily zeroed by an entity-spread mechanism that has
        // nothing to attenuate.
        return 1.0;
    }
    let sum: f64 = tags
        .iter()
        .map(|t| {
            let n = freq.count(t);
            // n = 0 means "the row carries this tag but no row in the
            // supplied corpus does" — likely a stale corpus snapshot.
            // Treat it as n = 1 (unique-tag full boost) rather than
            // exploding the formula at the n − 1 step (n = 0 makes
            // (n - 1)² = 1, which would over-attenuate by accident).
            let n_eff = n.max(1) as f64;
            1.0 / (1.0 + 0.001 * (n_eff - 1.0).powi(2))
        })
        .sum();
    sum / tags.len() as f64
}

/// A query against the storage backend.
///
/// `scope` is required — every memory belongs to exactly one scope and
/// queries cannot cross scope boundaries (Q2: scope is the
/// agent/user/session partition key).
///
/// **Filter semantics:** when `tags`, `text`, or `vector` are set, they
/// are **ANDed** — a memory must satisfy every non-empty filter to be
/// returned. Empty filters are ignored (a `tags: vec![]` matches all rows).
#[derive(Debug, Clone)]
pub struct Query {
    pub scope: String,
    pub limit: usize,
    pub offset: usize,
    pub tags: Vec<String>,
    /// Substring search against `content` (case-insensitive). Real backends
    /// will use FTS / pgvector; the contract is "find rows whose content
    /// matches `text`".
    pub text: Option<String>,
    /// Embedding vector for similarity search. Backends without vector
    /// support ignore this field.
    pub vector: Option<Vec<f32>>,
    /// Include archived versions in results. Defaults to `false` so
    /// callers see the live-data view by default. Set to `true` for
    /// audit / rollback flows that want the full lineage. Deleted rows
    /// are still excluded (use `Storage::history` for those).
    pub include_archived: bool,
    /// Half-open lower bound for [`Memory::session_date`] (inclusive).
    /// When `Some(t)`, only rows whose `session_date` is `>= t` are
    /// returned. Rows with `session_date = None` are excluded as soon
    /// as either bound is set — the caller asked for a temporal slice,
    /// and unstamped rows can't satisfy it.
    pub session_date_after: Option<DateTime<Utc>>,
    /// Half-open upper bound for [`Memory::session_date`] (exclusive).
    /// When `Some(t)`, only rows whose `session_date` is `< t` are
    /// returned. The exclusive upper bound mirrors common range-query
    /// conventions (e.g. "January 2023" = `[2023-01-01, 2023-02-01)`).
    pub session_date_before: Option<DateTime<Utc>>,
}

impl Query {
    /// Default query for a scope: limit 10, no filters, active rows only.
    pub fn for_scope(scope: impl Into<String>) -> Self {
        Self {
            scope: scope.into(),
            limit: 10,
            offset: 0,
            tags: Vec::new(),
            text: None,
            vector: None,
            include_archived: false,
            session_date_after: None,
            session_date_before: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_new_fills_defaults() {
        let m = Memory::new("user:alice", "loves blue");
        assert_eq!(m.scope, "user:alice");
        assert_eq!(m.content, "loves blue");
        assert_eq!(m.importance, 0.5);
        assert!(m.tags.is_empty());
        assert!(m.last_accessed.is_none());
        assert!(m.ttl_seconds.is_none());
        assert!(m.embedding.is_none());
    }

    #[test]
    fn memory_new_initialises_lifecycle_fields() {
        // M8a phase 3 — every fresh memory starts as Active version 1
        // with its own id as lineage_id (chain of length 1). A future
        // update produces a new row with the same lineage_id and
        // version + 1; this test locks the starting state.
        let m = Memory::new("u", "x");
        assert_eq!(m.status, MemoryStatus::Active);
        assert_eq!(m.version, 1);
        assert_eq!(m.lineage_id, m.id, "lineage_id starts at the row's own id");
    }

    #[test]
    fn memory_status_wire_format_round_trips() {
        // SQLite stores status as TEXT; serde uses lowercase. Verify
        // the as_str <-> FromStr round-trip is exact, otherwise the
        // adapter will fail to read back a row it wrote.
        for variant in [
            MemoryStatus::Active,
            MemoryStatus::Archived,
            MemoryStatus::Deleted,
        ] {
            let parsed: MemoryStatus = variant.as_str().parse().unwrap();
            assert_eq!(parsed, variant);
        }
        assert!("nonsense".parse::<MemoryStatus>().is_err());
    }

    #[test]
    fn memory_metadata_defaults_to_empty_object_not_null() {
        // M3/M4 code calling `m.metadata.as_object_mut()` must succeed
        // by default. The Q4 schema column is `NOT NULL DEFAULT '{}'` —
        // the Rust default must agree, otherwise the SQLite adapter will
        // serialize "null" into the column and downstream code breaks.
        let m = Memory::new("u", "x");
        assert_eq!(
            m.metadata,
            serde_json::Value::Object(serde_json::Map::new())
        );
        assert!(m.metadata.as_object().is_some());
        assert!(m.metadata.as_object().unwrap().is_empty());
    }

    #[test]
    fn memory_new_generates_unique_ids() {
        // v7 UUIDs are time-ordered but include a random component, so
        // two calls in the same nanosecond still produce distinct ids.
        let a = Memory::new("u", "x");
        let b = Memory::new("u", "x");
        assert_ne!(a.id, b.id);
    }

    #[test]
    fn with_importance_clamps_range() {
        // Below the floor.
        assert_eq!(Memory::new("u", "x").with_importance(-0.5).importance, 0.0);
        // Above the ceiling.
        assert_eq!(Memory::new("u", "x").with_importance(1.5).importance, 1.0);
        // In-range value passes through unchanged.
        assert_eq!(Memory::new("u", "x").with_importance(0.7).importance, 0.7);
    }

    #[test]
    fn with_importance_handles_nan() {
        // NaN would otherwise corrupt sort order via partial_cmp returning
        // None. Defense in depth: total_cmp in storage handles it; this is
        // the rejection at the construction boundary.
        let m = Memory::new("u", "x").with_importance(f64::NAN);
        assert!(!m.importance.is_nan());
        assert_eq!(m.importance, 0.5, "NaN falls back to default");
    }

    #[test]
    fn memory_new_initialises_recall_signals_to_empty() {
        // Phase 1 contract: new memories start with no recall history.
        // Defaulting to non-empty here would silently corrupt the future
        // scored-sweep math (a brand-new memory with `recall_count=1`
        // looks like it was already touched).
        let m = Memory::new("u", "x");
        assert_eq!(m.recall_count, 0);
        assert!(m.query_hashes.is_empty());
        assert!(m.recall_days.is_empty());
    }

    #[test]
    fn fifo_caps_match_openclaw_constants() {
        // Locks the borrowed values from openclaw
        // `short-term-promotion.ts:22-23` — diverging from upstream is a
        // decision that needs to be made deliberately, not by typo.
        assert_eq!(MAX_QUERY_HASHES, 32);
        assert_eq!(MAX_RECALL_DAYS, 16);
    }

    #[test]
    fn default_weights_sum_to_one() {
        // The "perfect row scores 1.0" property only holds when weights
        // sum to 1.0. Lock the property here so any future weight tweak
        // also retunes survival_threshold.
        let w = ScoreWeights::default();
        let total =
            w.frequency + w.relevance + w.diversity + w.recency + w.consolidation + w.conceptual;
        assert!((total - 1.0).abs() < 1e-9, "weights sum {total}, want 1.0");
    }

    #[test]
    fn score_grows_with_recall_count() {
        // Frequency component: log1p(recall_count). More recalls →
        // higher frequency contribution → higher score.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut quiet = Memory::new("u", "x");
        quiet.recall_count = 0;
        let mut noisy = Memory::new("u", "x");
        noisy.recall_count = 10;
        // Tie all other inputs so the only delta is recall_count.
        noisy.created_at = quiet.created_at;
        noisy.importance = quiet.importance;

        let s_quiet = quiet.score(now, &weights, half_life);
        let s_noisy = noisy.score(now, &weights, half_life);
        assert!(s_noisy > s_quiet, "noisy={s_noisy} quiet={s_quiet}");
    }

    #[test]
    fn score_recency_uses_half_life_decay() {
        // A row touched 14 days ago (one half-life) has recency = 0.5.
        // A row touched 0 days ago has recency = 1.0.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut fresh = Memory::new("u", "x");
        fresh.created_at = now;
        fresh.last_accessed = Some(now);

        let mut aged = Memory::new("u", "x");
        aged.created_at = now - half_life;
        aged.last_accessed = Some(now - half_life);
        // Tie everything else.
        aged.importance = fresh.importance;

        let s_fresh = fresh.score(now, &weights, half_life);
        let s_aged = aged.score(now, &weights, half_life);
        // Recency is the only differing component, weighted at 0.15.
        // fresh recency = 1.0, aged = 0.5. Difference ≈ 0.075.
        let delta = s_fresh - s_aged;
        assert!(
            (delta - 0.075).abs() < 0.01,
            "expected ~0.075 delta, got {delta}"
        );
    }

    #[test]
    fn score_recency_falls_back_to_created_at_when_never_accessed() {
        // last_accessed is None → fall back to created_at. A row created
        // one half-life ago and never touched should have recency = 0.5.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut never = Memory::new("u", "x");
        never.created_at = now - half_life;
        never.last_accessed = None;

        let mut touched = Memory::new("u", "x");
        touched.created_at = now - Duration::days(365); // ancient
        touched.last_accessed = Some(now - half_life); // touched one half-life ago
        touched.importance = never.importance;

        let s_never = never.score(now, &weights, half_life);
        let s_touched = touched.score(now, &weights, half_life);
        // Both should have recency ≈ 0.5; only created_at differs.
        // The created_at ancientness shouldn't affect the score.
        assert!(
            (s_never - s_touched).abs() < 1e-6,
            "fall-back path should be equivalent: never={s_never} touched={s_touched}"
        );
    }

    #[test]
    fn score_diversity_caps_at_saturation() {
        // 5+ distinct query hashes saturates the diversity component.
        // Going from 5 to 32 should not increase the score.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut at_saturation = Memory::new("u", "x");
        at_saturation.query_hashes = (0..5).map(|i| format!("h{i}")).collect();

        let mut past_saturation = Memory::new("u", "x");
        past_saturation.query_hashes = (0..32).map(|i| format!("h{i}")).collect();
        past_saturation.created_at = at_saturation.created_at;
        past_saturation.importance = at_saturation.importance;

        let s_at = at_saturation.score(now, &weights, half_life);
        let s_past = past_saturation.score(now, &weights, half_life);
        assert!((s_at - s_past).abs() < 1e-9, "diversity must cap");
    }

    #[test]
    fn score_consolidation_grows_with_distinct_days() {
        // More distinct recall_days = stronger consolidation. The
        // spaced-rep proxy: a memory recalled on 8 different days is
        // better consolidated than one recalled on 1 day.
        use chrono::NaiveDate;
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mk = |days: usize| {
            let mut m = Memory::new("u", "x");
            m.recall_days = (0..days)
                .map(|i| {
                    NaiveDate::from_ymd_opt(2026, 5, 1)
                        .unwrap()
                        .checked_add_days(chrono::Days::new(i as u64))
                        .unwrap()
                })
                .collect();
            m
        };

        let one_day = mk(1);
        let eight_days = mk(8);
        let s_one = one_day.score(now, &weights, half_life);
        let s_eight = eight_days.score(now, &weights, half_life);
        assert!(s_eight > s_one, "8 days={s_eight} > 1 day={s_one}");
    }

    #[test]
    fn score_perfect_row_approaches_one() {
        // A row that saturates every component should score ≈ 1.0
        // because the default weights sum to 1.0. Tiny epsilon allows
        // for `recency = 1.0` only when last_touch == now exactly.
        use chrono::NaiveDate;
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut perfect = Memory::new("u", "x");
        perfect.importance = 1.0;
        perfect.recall_count = 100; // > saturation of 10
        perfect.query_hashes = (0..32).map(|i| format!("h{i}")).collect();
        perfect.recall_days = (0..16)
            .map(|i| {
                NaiveDate::from_ymd_opt(2026, 1, 1)
                    .unwrap()
                    .checked_add_days(chrono::Days::new(i as u64))
                    .unwrap()
            })
            .collect();
        perfect.tags = (0..6).map(|i| format!("t{i}")).collect();
        perfect.last_accessed = Some(now); // recency = 1.0 exactly

        let score = perfect.score(now, &weights, half_life);
        assert!(
            score > 0.99,
            "perfect row should score near 1.0, got {score}"
        );
        assert!(score <= 1.0 + 1e-9, "should not exceed 1.0, got {score}");
    }

    #[test]
    fn score_brand_new_memory_is_above_default_threshold() {
        // Sanity: a freshly-created memory with importance=0.5, no
        // recalls, no tags should still score above the default
        // survival_threshold. Otherwise sweep would delete every
        // newly-extracted memory the first time it runs.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let m = Memory::new("u", "x"); // defaults
        let score = m.score(now, &weights, half_life);
        // Fresh: relevance=0.5*0.30=0.15, recency=1.0*0.15=0.15. Sum=0.30.
        assert!(
            score > 0.05,
            "fresh memory should survive default threshold, got {score}"
        );
    }

    #[test]
    fn query_for_scope_defaults_are_sensible() {
        let q = Query::for_scope("user:alice");
        assert_eq!(q.scope, "user:alice");
        assert_eq!(q.limit, 10);
        assert_eq!(q.offset, 0);
        assert!(q.tags.is_empty());
        assert!(q.text.is_none());
        assert!(q.vector.is_none());
    }

    // ----------------------------------------------------------------
    // M8b-F — spread-attenuated entity boost. Done-when criterion: a
    // row tagged ["user"] with n=1000 must score measurably lower on
    // diversity than a row tagged ["dr_chen"] with n=3.
    // ----------------------------------------------------------------

    #[test]
    fn tag_frequency_counts_occurrences_across_corpus() {
        let mut a = Memory::new("u", "a");
        a.tags = vec!["user".into(), "color".into()];
        let mut b = Memory::new("u", "b");
        b.tags = vec!["user".into(), "food".into()];
        let mut c = Memory::new("u", "c");
        c.tags = vec!["user".into()];
        let freq = TagFrequency::from_memories(&[a, b, c]);
        assert_eq!(freq.count("user"), 3);
        assert_eq!(freq.count("color"), 1);
        assert_eq!(freq.count("food"), 1);
        assert_eq!(freq.count("missing"), 0);
    }

    #[test]
    fn score_with_corpus_none_matches_score_exactly() {
        // Backwards-compat guard: passing `None` for the tag stats
        // must reproduce the M7b score exactly. Otherwise existing
        // sweep callers (and the test suite that pins the contract)
        // would silently shift.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut m = Memory::new("u", "x");
        m.tags = vec!["alpha".into(), "beta".into()];
        m.recall_count = 5;
        m.query_hashes = (0..3).map(|i| format!("h{i}")).collect();

        let bare = m.score(now, &weights, half_life);
        let with_none = m.score_with_corpus(now, &weights, half_life, None);
        assert!((bare - with_none).abs() < 1e-12);
    }

    #[test]
    fn score_with_corpus_attenuates_high_frequency_tag() {
        // M8b-F done-when: a row tagged ["user"] (n=1000) must score
        // measurably lower on the diversity contribution than a row
        // tagged ["dr_chen"] (n=3). We give both rows the same
        // query_hashes so the only difference is the entity boost.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut common_freq = TagFrequency::default();
        for _ in 0..1000 {
            common_freq.counts.insert("user".into(), 1000);
        }
        common_freq.counts.insert("dr_chen".into(), 3);

        let make = |tag: &str| -> Memory {
            let mut m = Memory::new("u", "content");
            m.tags = vec![tag.into()];
            // Both rows have the same diversity input.
            m.query_hashes = (0..5).map(|i| format!("h{i}")).collect();
            // Hold all other components fixed too.
            m.created_at = now;
            m.last_accessed = Some(now);
            m.importance = 0.0;
            m.recall_count = 0;
            m.recall_days = Vec::new();
            m
        };

        let common_row = make("user");
        let rare_row = make("dr_chen");

        let common_score =
            common_row.score_with_corpus(now, &weights, half_life, Some(&common_freq));
        let rare_score = rare_row.score_with_corpus(now, &weights, half_life, Some(&common_freq));

        // Rare-tag row scores measurably higher.
        assert!(
            rare_score > common_score,
            "rare-tag score ({rare_score}) must beat common-tag score ({common_score})"
        );
        // Sanity-check the magnitude: at n=1000 the boost is ~0.001;
        // at n=3 the boost is ~0.996. The diversity contribution to
        // the total score with default weight 0.15 and saturated
        // diversity_base = 1.0 should differ by ~0.15 · (0.996 - 0.001).
        let expected_delta = 0.15_f64 * (0.996 - 0.001);
        let actual_delta = rare_score - common_score;
        assert!(
            (actual_delta - expected_delta).abs() < 0.01,
            "expected ~{expected_delta} delta, got {actual_delta}"
        );
    }

    #[test]
    fn score_with_corpus_no_tags_means_neutral_boost() {
        // A row with no tags has no entity signal; the boost must be
        // 1.0 (neutral) so passing tag stats doesn't suddenly zero
        // out a diversity contribution from query_hashes.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut m = Memory::new("u", "x");
        // No tags.
        assert!(m.tags.is_empty());
        m.query_hashes = vec![
            "h0".into(),
            "h1".into(),
            "h2".into(),
            "h3".into(),
            "h4".into(),
        ];

        let mut freq = TagFrequency::default();
        freq.counts.insert("anything".into(), 9999);

        let bare = m.score(now, &weights, half_life);
        let with_freq = m.score_with_corpus(now, &weights, half_life, Some(&freq));
        assert!(
            (bare - with_freq).abs() < 1e-12,
            "no-tag row must not be attenuated by entity boost"
        );
    }

    // ----------------------------------------------------------------
    // UI-A — score_breakdown contract: every component in [0, 1] and
    // the weighted sum equals Memory::score within float epsilon.
    // ----------------------------------------------------------------

    #[test]
    fn score_breakdown_components_in_unit_interval() {
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        // A populated row that exercises every component non-trivially.
        let mut m = Memory::new("u", "x");
        m.recall_count = 5;
        m.importance = 0.7;
        m.query_hashes = (0..3).map(|i| format!("h{i}")).collect();
        m.recall_days = (0..4)
            .map(|i| {
                NaiveDate::from_ymd_opt(2026, 1, 1)
                    .unwrap()
                    .checked_add_days(chrono::Days::new(i))
                    .unwrap()
            })
            .collect();
        m.tags = vec!["color".into(), "vehicle".into()];

        let b = m.score_breakdown(now, &weights, half_life, None);
        for (name, v) in [
            ("frequency", b.frequency),
            ("relevance", b.relevance),
            ("diversity", b.diversity),
            ("recency", b.recency),
            ("consolidation", b.consolidation),
            ("conceptual", b.conceptual),
        ] {
            assert!(
                (0.0..=1.0).contains(&v) && v.is_finite(),
                "{name} = {v} fell outside [0, 1]"
            );
        }
    }

    #[test]
    fn score_breakdown_weighted_total_matches_score() {
        // The contract: `score(...) == score_breakdown(...).weighted_total(weights)`.
        // Float-epsilon equality, not exact, because the component math
        // and the weighted sum take slightly different code paths.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut m = Memory::new("u", "test");
        m.recall_count = 7;
        m.importance = 0.42;
        m.query_hashes = vec!["a".into(), "b".into(), "c".into()];
        m.recall_days = vec![
            NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 5, 2).unwrap(),
        ];
        m.tags = vec!["alpha".into()];
        m.last_accessed = Some(now - Duration::days(3));

        let scalar = m.score(now, &weights, half_life);
        let total = m
            .score_breakdown(now, &weights, half_life, None)
            .weighted_total(&weights);
        assert!(
            (scalar - total).abs() < 1e-12,
            "score breakdown must reconstruct score: scalar={scalar}, total={total}"
        );
    }

    #[test]
    fn score_breakdown_with_corpus_attenuates_diversity_only() {
        // Sanity-check that the entity boost lands on `diversity` and
        // nothing else. Compare two breakdowns of the same row, one
        // with corpus stats and one without; only the diversity field
        // should differ.
        let now = Utc::now();
        let weights = ScoreWeights::default();
        let half_life = Duration::days(14);

        let mut m = Memory::new("u", "test");
        m.tags = vec!["common_tag".into()];
        m.query_hashes = vec!["h1".into(), "h2".into(), "h3".into()];

        let mut freq = TagFrequency::default();
        freq.counts.insert("common_tag".into(), 500);

        let bare = m.score_breakdown(now, &weights, half_life, None);
        let with_freq = m.score_breakdown(now, &weights, half_life, Some(&freq));

        assert!((bare.frequency - with_freq.frequency).abs() < 1e-12);
        assert!((bare.relevance - with_freq.relevance).abs() < 1e-12);
        assert!((bare.recency - with_freq.recency).abs() < 1e-12);
        assert!((bare.consolidation - with_freq.consolidation).abs() < 1e-12);
        assert!((bare.conceptual - with_freq.conceptual).abs() < 1e-12);
        assert!(
            with_freq.diversity < bare.diversity,
            "common-tag row must have attenuated diversity"
        );
    }
}
