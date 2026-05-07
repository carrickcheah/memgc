//! `retrieve()` — find relevant memories for a query.
//!
//! Pure storage-side operation: no LLM call, no embedding computation in
//! v1. The Storage trait does the filtering work (scope, text, tags) and
//! we touch each result so M5's governor (and the future PromotedMemory
//! tier from Q2) can use last_accessed as a recall-frequency signal.
//!
//! ## Submodules
//!
//! - [`bm25`] — BM25 scorer + Mem0's query-length-adaptive sigmoid.
//!   Used by M8b-E's hybrid recall to combine vector cosine and lexical
//!   score on a comparable [0, 1] scale.

pub mod bm25;
pub mod intent;
pub use bm25::{Bm25Scorer, CorpusStats, bm25_sigmoid, tokenize};
pub use intent::{QueryIntent, classify};

use crate::llm::{EmbedError, Embedder};
use crate::memory::{Memory, Query};
use crate::storage::{Storage, StorageError};
use chrono::Utc;
use regex::Regex;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use uuid::Uuid;

/// Maximum query length passed through unchanged. Borrowed from
/// mempalace `query_sanitizer.py:28` (`SAFE_QUERY_LENGTH = 200`).
///
/// Above this threshold, real agent callers tend to prepend their
/// system prompt to a short question, which collapses recall (mempalace
/// measured 89.8% → 1.0% R@10 in their issue #333). The sanitizer
/// strips the prepended noise so the search runs against the actual
/// trailing question.
const SAFE_QUERY_LENGTH: usize = 200;

/// Errors `retrieve()` can return.
#[derive(Debug, thiserror::Error)]
pub enum RetrieveError {
    /// Reading from the user's storage backend failed.
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),

    /// The embedder failed (network / provider / response shape).
    /// Surfaces from `retrieve_hybrid` when the query embedding can't
    /// be computed; the lexical retrieve path never produces this.
    #[error("embed error: {0}")]
    Embed(#[from] EmbedError),

    /// The embedder returned an empty batch when one vector was
    /// requested. This is a provider contract violation — every
    /// known embedder returns one vector per input — but defending
    /// against it here is cheaper than tracking down the panic later.
    #[error("embedder returned no vectors for the query")]
    EmptyEmbedding,
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, RetrieveError>;

/// Strip prepended system-prompt noise from an over-long query.
///
/// Strategy (in order of preference):
/// 1. Queries up to [`SAFE_QUERY_LENGTH`] pass through byte-identical.
/// 2. If the text contains a `?`, return everything between the last
///    sentence boundary before the final `?` and the `?` itself — that's
///    the trailing question.
/// 3. Otherwise return the trailing sentence ending in `.`, `!`, or `?`.
/// 4. Last resort: take the trailing [`SAFE_QUERY_LENGTH`] chars.
///
/// Strategies 2 and 3 are character-aware (use the trailing string slice
/// from a UTF-8 char boundary, never split inside a multibyte glyph).
fn sanitize_query(text: &str) -> Cow<'_, str> {
    if text.len() <= SAFE_QUERY_LENGTH {
        return Cow::Borrowed(text);
    }

    // Strategy 2 — last interrogative.
    if let Some(q_end) = text.rfind('?')
        && let Some(q) = trailing_sentence_ending_at(text, q_end)
    {
        return Cow::Owned(q);
    }

    // Strategy 3 — last sentence terminator (period or bang).
    if let Some(end) = text.rfind(['.', '!'])
        && let Some(s) = trailing_sentence_ending_at(text, end)
    {
        return Cow::Owned(s);
    }

    // Strategy 4 — trailing N chars on a UTF-8 boundary.
    let mut start = text.len().saturating_sub(SAFE_QUERY_LENGTH);
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    Cow::Owned(text[start..].trim().to_string())
}

/// Given a sentence-terminator position `end` (inclusive), walk backward
/// to the previous sentence boundary (or start of text) and return the
/// trimmed slice from that boundary through `end`. Returns `None` when
/// the slice is empty after trimming.
///
/// The terminator characters `.`, `!`, `?` are all single-byte ASCII, so
/// any position one past such a terminator (or `0`) is guaranteed to sit
/// on a UTF-8 char boundary — no extra boundary walk is required here.
fn trailing_sentence_ending_at(text: &str, end: usize) -> Option<String> {
    debug_assert!(end < text.len() && text.is_char_boundary(end + 1));
    let prefix = &text[..end];
    let start = prefix.rfind(['.', '!', '?']).map(|i| i + 1).unwrap_or(0);
    let slice = text[start..=end].trim();
    if slice.is_empty() {
        None
    } else {
        Some(slice.to_string())
    }
}

/// Find up to `limit` memories in `scope` whose content matches
/// `query_text` (case-insensitive substring). Pass an empty string to
/// retrieve memories without a text filter (sorted by importance, then
/// recency — the storage trait's contract).
///
/// Side effect: every returned memory has its `last_accessed` updated to
/// "now" via `Storage::touch`. This is the recall-frequency signal — M5's
/// governor and the future PromotedMemory tier rely on it.
pub async fn retrieve<S: Storage>(
    storage: &S,
    scope: &str,
    query_text: &str,
    limit: usize,
) -> Result<Vec<Memory>> {
    // M7a phase 4 — strip prepended system-prompt noise from over-long
    // queries before searching. See mempalace `query_sanitizer.py:7-18`
    // (89.8% → 1.0% R@10 cliff documented in their issue #333).
    let sanitized = sanitize_query(query_text);
    let query = Query {
        scope: scope.to_string(),
        limit,
        offset: 0,
        tags: Vec::new(),
        text: (!sanitized.is_empty()).then(|| sanitized.into_owned()),
        vector: None,
        include_archived: false,
    };

    let memories = storage.query(&query).await?;

    // Update last_accessed for each retrieved row. Errors here are
    // intentionally swallowed — touching is a best-effort metric, not a
    // hard correctness invariant. If a backend's touch fails, retrieval
    // still returned correct data.
    let now = Utc::now();
    for memory in &memories {
        let _ = storage.touch(memory.id, now).await;
    }

    Ok(memories)
}

/// Tuning knobs for [`retrieve_hybrid`]. Defaults: `limit = 10`,
/// `rrf_k = 60`, `rrf_weight = 0.7`, `cosine_weight = 0.3`,
/// `candidate_multiplier = 3`.
///
/// The merge runs Reciprocal Rank Fusion (RRF) across the vector and
/// lexical channels, then blends the normalized RRF score with raw
/// cosine for a final re-rank. RRF operates on rank position rather
/// than raw scores, so it handles the very different score scales
/// produced by cosine vs BM25 gracefully. Borrowed from gbrain's
/// `hybrid.ts` retrieval pipeline; the K=60 constant is the canonical
/// value (Cormack, Clarke & Buettcher 2009) and the 0.7/0.3 blend
/// matches gbrain's tuned weights.
#[derive(Debug, Clone)]
pub struct RetrieveConfig {
    /// Final number of memories returned. Default 10.
    pub limit: usize,
    /// RRF dampening constant — the larger, the less sensitive the
    /// fusion is to small rank differences. Default 60.
    pub rrf_k: f64,
    /// Weight on the normalized RRF score in the post-fusion blend.
    /// Default 0.7.
    pub rrf_weight: f64,
    /// Weight on the raw cosine similarity in the post-fusion blend.
    /// Memories that surface only from BM25 contribute 0 here — they
    /// still rank via their RRF component. Default 0.3.
    pub cosine_weight: f64,
    /// Per-channel candidate pool: each underlying search fetches
    /// `limit * candidate_multiplier` rows so the ID-merge has
    /// enough overlap to find rows scoring on both signals. Default 3
    /// matches MemOS's reference implementation.
    pub candidate_multiplier: usize,
}

impl Default for RetrieveConfig {
    fn default() -> Self {
        Self {
            limit: 10,
            rrf_k: 60.0,
            rrf_weight: 0.7,
            cosine_weight: 0.3,
            candidate_multiplier: 3,
        }
    }
}

/// Adjust `base` for the detected query intent. Pure function.
///
/// Temporal queries get:
/// - smaller `cosine_weight` (semantic neighbours of "yesterday" are
///   noise; exact date strings are what BM25 picks up),
/// - larger `candidate_multiplier` (so more date-prefixed memories
///   surface in the candidate pool).
///
/// Entity / Event / General keep the base config — `Entity` gravitates
/// naturally toward cosine via the embedder, and `Event` doesn't have a
/// distinct lexical signature worth biasing for.
fn tune_for_intent(base: &RetrieveConfig, intent: QueryIntent) -> RetrieveConfig {
    let mut cfg = base.clone();
    if intent == QueryIntent::Temporal {
        cfg.rrf_weight = 0.9;
        cfg.cosine_weight = 0.1;
        cfg.candidate_multiplier = base.candidate_multiplier.max(5);
    }
    cfg
}

/// Hybrid recall: vector cosine + BM25 lexical, fused via Reciprocal
/// Rank Fusion + cosine re-score.
///
/// Runs the two channels concurrently via `tokio::join!` so the
/// embedder request and the lexical scan overlap. Each channel
/// contributes its rank position (1, 2, 3, …) to a fused RRF score,
/// which is then normalized to [0, 1] and blended with raw cosine
/// for a final re-rank:
///
/// ```text
/// rrf(memory)         = Σ over channels: 1 / (rrf_k + rank)
/// normalized_rrf      = rrf(memory) / max(rrf)
/// final(memory)       = rrf_weight · normalized_rrf
///                     + cosine_weight · cosine_similarity
/// ```
///
/// Memories that surface only from BM25 contribute 0 to the cosine
/// term — they still rank via their RRF component. This makes the
/// hybrid robust to phrasing: an exact-keyword match BM25 picks up
/// rescues a semantic miss the embedder made, and a high-cosine
/// rerank polishes the final order among rank-tied candidates.
///
/// `last_accessed` is updated for every returned memory (recall-
/// frequency signal). Storage failures from `touch()` are swallowed
/// the same way `retrieve()` swallows them.
pub async fn retrieve_hybrid<S, E>(
    storage: &S,
    embedder: &E,
    scope: &str,
    query_text: &str,
    config: &RetrieveConfig,
) -> Result<Vec<Memory>>
where
    S: Storage,
    E: Embedder,
{
    let sanitized = sanitize_query(query_text);

    // Detect intent before retrieval so the candidate pool size and
    // post-fusion weights can adapt. Pure regex — no LLM round-trip.
    let intent = classify(&sanitized);
    let tuned = tune_for_intent(config, intent);

    // Compute the query embedding before scheduling the join — the
    // embedder is the only step that genuinely *requires* await
    // before we can dispatch the storage calls. Once we have the
    // vector, the two storage calls run in parallel.
    let mut q_embeds = embedder.embed(vec![sanitized.clone().into_owned()]).await?;
    let q_embed = q_embeds.pop().ok_or(RetrieveError::EmptyEmbedding)?;

    let candidate_n = tuned
        .limit
        .saturating_mul(tuned.candidate_multiplier)
        .max(1);
    let scope_owned = scope;

    let vec_fut = storage.search_by_embedding(scope_owned, &q_embed, candidate_n);
    let bm25_fut = storage.search_by_text(scope_owned, &sanitized, candidate_n);
    let (vec_results, bm25_results) = tokio::join!(vec_fut, bm25_fut);
    let vec_results = vec_results?;
    let bm25_results = bm25_results?;

    let merged = merge_by_id(vec_results, bm25_results, &tuned);
    let boosted = apply_question_signal_boosts(&sanitized, merged, &tuned);
    let limited: Vec<Memory> = boosted
        .into_iter()
        .take(tuned.limit)
        .map(|(m, _)| m)
        .collect();

    // Touch every returned row — same recall-frequency contract as
    // `retrieve()`. Failures here are best-effort, not correctness.
    let now = Utc::now();
    for memory in &limited {
        let _ = storage.touch(memory.id, now).await;
    }

    Ok(limited)
}

/// Fuse two ranked result lists via RRF + cosine re-score.
/// Public for unit testing; not re-exported at lib root because the
/// shape is internal to `retrieve_hybrid`.
///
/// Each memory accumulates `1 / (rrf_k + rank)` from each channel it
/// appears in. The summed RRF is then normalized by the global max
/// so it sits on [0, 1]; final order = `rrf_weight · norm_rrf +
/// cosine_weight · cosine`. Cosine for BM25-only hits is 0.
///
/// Returns `(memory, score)` pairs sorted by score descending. The
/// score is preserved (rather than discarded) so post-fusion stages
/// like [`apply_question_signal_boosts`] can multiply it.
fn merge_by_id(
    vec_results: Vec<(Memory, f64)>,
    bm25_results: Vec<(Memory, f64)>,
    config: &RetrieveConfig,
) -> Vec<(Memory, f64)> {
    // Map id → (memory, summed_rrf, cosine). Cosine is captured from
    // vec_results only; BM25-only hits leave it at 0. Rank is 0-based
    // in the input lists; the RRF formula uses 1-based rank, so we add
    // 1 inside the denominator.
    let mut by_id: HashMap<Uuid, (Memory, f64, f64)> = HashMap::new();

    for (rank, (m, cosine)) in vec_results.into_iter().enumerate() {
        let rrf = 1.0 / (config.rrf_k + (rank + 1) as f64);
        let entry = by_id.entry(m.id).or_insert_with(|| (m.clone(), 0.0, 0.0));
        entry.1 += rrf;
        entry.2 = cosine;
    }

    for (rank, (m, _bm25)) in bm25_results.into_iter().enumerate() {
        let rrf = 1.0 / (config.rrf_k + (rank + 1) as f64);
        let entry = by_id.entry(m.id).or_insert_with(|| (m.clone(), 0.0, 0.0));
        entry.1 += rrf;
    }

    // Normalize summed RRF to [0, 1] so the post-fusion blend with raw
    // cosine has comparable scales. With K=60 and ~30 candidates per
    // channel, the largest possible sum ≈ 0.033 — without
    // normalization the cosine term would dominate.
    let max_rrf = by_id
        .values()
        .map(|(_, r, _)| *r)
        .fold(0.0_f64, f64::max);

    let mut combined: Vec<(Memory, f64)> = by_id
        .into_values()
        .map(|(m, rrf, cosine)| {
            let norm_rrf = if max_rrf > 0.0 { rrf / max_rrf } else { 0.0 };
            let score = config.rrf_weight * norm_rrf + config.cosine_weight * cosine;
            (m, score)
        })
        .collect();
    combined.sort_by(|a, b| b.1.total_cmp(&a.1));
    combined
}

/// Capitalised words that match the proper-noun regex but are NOT real
/// proper nouns — months, weekdays, common sentence-initial cap-words,
/// modal verbs, question words, pronouns. Borrowed from mempalace's
/// `locomo_bench.py:329-368` empirically-tuned filter list.
///
/// The regex `\b[A-Z][a-z]{2,15}\b` catches every Title-Case word; this
/// list filters out the false positives so a query starting with
/// "Recently Alice mentioned…" only contributes "Alice" to the
/// proper-noun overlap calculation.
const NOT_NAMES: &[&str] = &[
    // Weekdays
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    // Months
    "January",
    "February",
    "March",
    "April",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
    // Sentence-initial adverbs / fillers
    "Recently",
    "Just",
    "Very",
    "Today",
    "Yesterday",
    "Tomorrow",
    "Also",
    "Then",
    "Therefore",
    "However",
    "Nevertheless",
    "Otherwise",
    "Sometimes",
    "Always",
    "Never",
    "Often",
    "Rarely",
    "Maybe",
    "Perhaps",
    "Probably",
    "Actually",
    "Really",
    "Truly",
    "Certainly",
    "Indeed",
    // Modals / auxiliaries
    "Could",
    "Should",
    "Would",
    "Might",
    "Must",
    "Will",
    "Shall",
    "Have",
    "Has",
    "Had",
    "Does",
    "Did",
    "Was",
    "Were",
    "Been",
    "Being",
    // Question words
    "What",
    "When",
    "Where",
    "Which",
    "Whose",
    "Whom",
    "Why",
    "How",
    // Pronouns / determiners
    "They",
    "Them",
    "Their",
    "There",
    "These",
    "Those",
    "This",
    "That",
    "Your",
    "Yours",
    "Mine",
    "Ours",
    "Hers",
    // Conjunctions / temporal
    "Because",
    "Although",
    "Though",
    "While",
    "Whereas",
    "Unless",
    "Until",
    "Since",
    "Before",
    "After",
    "During",
    // Pure-cap remnants
    "The",
    "And",
    "But",
    "For",
    "With",
    "From",
    "Into",
    "Onto",
    "Upon",
    "About",
];

/// Stop words used by the keyword-overlap boost (Boost 3). Filters
/// ubiquitous tokens that share between any pair of texts and would
/// dilute the overlap signal. ~30 entries — small intentionally so
/// real content words (verbs, nouns, adjectives) survive filtering.
const STOP_WORDS: &[&str] = &[
    "the", "a", "an", "is", "are", "was", "were", "be", "been", "being", "have", "has", "had",
    "do", "does", "did", "will", "would", "shall", "should", "may", "might", "must", "can",
    "could", "of", "to", "in", "on", "at", "by", "for", "with", "about", "from", "as", "and",
    "or", "but", "if", "then", "so", "what", "when", "where", "who", "whom", "whose", "which",
    "why", "how", "this", "that", "these", "those", "i", "you", "he", "she", "it", "we", "they",
    "me", "him", "her", "us", "them", "my", "your", "his", "its", "our", "their", "there", "here",
];

/// Extract proper-noun candidates from `text`. Matches Title-Case
/// tokens between 3 and 16 characters then filters by [`NOT_NAMES`].
///
/// Returns lowercased strings so query↔memory comparison is
/// case-insensitive (the source text might be "Alice", the memory might
/// be "alice mentioned" after lower-cased BM25 tokenization).
fn extract_proper_nouns(text: &str) -> HashSet<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\b[A-Z][a-z]{2,15}\b").expect("static regex compiles"));
    re.find_iter(text)
        .map(|m| m.as_str().to_string())
        .filter(|n| !NOT_NAMES.contains(&n.as_str()))
        .map(|n| n.to_lowercase())
        .collect()
}

/// Extract quoted phrases from `text`. Both ASCII `"..."` and the
/// curly variants `"..."` are recognised — agent prompts vary on this.
/// Returns each inner string lowercased so memory comparison is
/// case-insensitive.
fn extract_quoted_phrases(text: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        // ASCII straight quotes OR Unicode curly left/right pair.
        Regex::new(r#""([^"]+)"|\u{201C}([^\u{201D}]+)\u{201D}"#).expect("static regex compiles")
    });
    re.captures_iter(text)
        .filter_map(|cap| cap.get(1).or_else(|| cap.get(2)))
        .map(|m| m.as_str().to_lowercase())
        .filter(|s| !s.trim().is_empty())
        .collect()
}

/// Lowercase, alphanumeric-split, stop-word-filtered tokens. Reuses
/// [`bm25::tokenize`] for consistency with the lexical scorer so a
/// keyword that BM25 indexed will also count toward overlap.
fn non_stopword_tokens(text: &str) -> HashSet<String> {
    bm25::tokenize(text)
        .into_iter()
        .filter(|t| !STOP_WORDS.contains(&t.as_str()))
        .collect()
}

/// Apply post-fusion question-signal boosts to the top `limit * 2`
/// candidates. Each boost is a multiplicative factor on the score:
///
/// 1. **Proper-noun overlap** — `1.0 + 0.20 * overlap_count` for each
///    Title-Case name shared between query and memory after filtering
///    [`NOT_NAMES`]. Lifts memories that mention the same person /
///    place / project that the query asked about.
/// 2. **Quoted-phrase exact match** — `1.40` if any quoted segment in
///    the query appears verbatim (case-insensitive) in the memory.
///    Captures cases like `"Finding Freedom"` where a vector search
///    might place the canonical reference at rank 25 because the
///    surrounding wording is unrelated.
/// 3. **Keyword overlap** — `1.0 + 0.10 * min(overlap, 5)` over
///    non-stopword tokens shared between query and memory. Capped at
///    5 to avoid runaway boosts on long memories.
///
/// Boosts are applied in sequence (multiplicatively) and scoring is
/// only changed for the top `limit * 2` candidates — the tail of the
/// candidate pool is preserved unboosted so it can still be picked up
/// if the top of the boosted list ties.
///
/// Reference: mempalace's hybrid_v4/v5 (`locomo_bench.py:329-368,
/// 884-909`). Their measurement: ~+5 to +8 LoCoMo conv-1 points from
/// these three boosts combined.
fn apply_question_signal_boosts(
    query: &str,
    candidates: Vec<(Memory, f64)>,
    config: &RetrieveConfig,
) -> Vec<(Memory, f64)> {
    let query_names = extract_proper_nouns(query);
    let query_quotes = extract_quoted_phrases(query);
    let query_tokens = non_stopword_tokens(query);

    // No-signal queries (e.g. "what") skip the work entirely. The early
    // exit keeps the hot path cheap and guarantees rank-stability for
    // queries with no extractable signals.
    if query_names.is_empty() && query_quotes.is_empty() && query_tokens.is_empty() {
        return candidates;
    }

    let boost_window = config.limit.saturating_mul(2).max(1);
    let mut boosted: Vec<(Memory, f64)> = candidates
        .into_iter()
        .enumerate()
        .map(|(idx, (m, score))| {
            if idx >= boost_window {
                // Outside the boost window — pass through unchanged.
                return (m, score);
            }
            let mut factor = 1.0_f64;

            // Boost 1 — proper-noun overlap.
            if !query_names.is_empty() {
                let mem_names = extract_proper_nouns(&m.content);
                let overlap = query_names.intersection(&mem_names).count() as f64;
                if overlap > 0.0 {
                    factor *= 1.0 + 0.20 * overlap;
                }
            }

            // Boost 2 — exact quoted-phrase match.
            if !query_quotes.is_empty() {
                let mem_lower = m.content.to_lowercase();
                if query_quotes.iter().any(|q| mem_lower.contains(q)) {
                    factor *= 1.40;
                }
            }

            // Boost 3 — non-stopword keyword overlap (capped at 5).
            if !query_tokens.is_empty() {
                let mem_tokens = non_stopword_tokens(&m.content);
                let overlap = query_tokens.intersection(&mem_tokens).count().min(5) as f64;
                if overlap > 0.0 {
                    factor *= 1.0 + 0.10 * overlap;
                }
            }

            (m, score * factor)
        })
        .collect();

    boosted.sort_by(|a, b| b.1.total_cmp(&a.1));
    boosted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Memory;
    use crate::storage::InMemoryStorage;

    /// Save `n` distinct test memories in `scope`, return them.
    async fn seed(storage: &InMemoryStorage, scope: &str, contents: &[&str]) -> Vec<Memory> {
        let mut memories = Vec::with_capacity(contents.len());
        for content in contents {
            let m = Memory::new(scope, *content);
            storage.save(m.clone()).await.unwrap();
            memories.push(m);
        }
        memories
    }

    #[tokio::test]
    async fn returns_matching_memories_for_text_query() {
        let storage = InMemoryStorage::new();
        seed(
            &storage,
            "u",
            &[
                "User prefers dark mode",
                "User dislikes popups",
                "User's birthday is March 12",
            ],
        )
        .await;

        let results = retrieve(&storage, "u", "dark", 10).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].content, "User prefers dark mode");
    }

    #[tokio::test]
    async fn empty_query_string_returns_all_in_scope() {
        let storage = InMemoryStorage::new();
        seed(&storage, "u", &["a", "b", "c"]).await;

        let results = retrieve(&storage, "u", "", 10).await.unwrap();
        assert_eq!(results.len(), 3);
    }

    #[tokio::test]
    async fn scope_isolation_holds() {
        let storage = InMemoryStorage::new();
        seed(&storage, "alice", &["alice secret"]).await;
        seed(&storage, "bob", &["bob secret"]).await;

        let alice = retrieve(&storage, "alice", "secret", 10).await.unwrap();
        assert_eq!(alice.len(), 1);
        assert_eq!(alice[0].content, "alice secret");
    }

    #[tokio::test]
    async fn limit_is_honored() {
        let storage = InMemoryStorage::new();
        seed(&storage, "u", &["x1", "x2", "x3", "x4", "x5"]).await;

        let results = retrieve(&storage, "u", "x", 3).await.unwrap();
        assert_eq!(results.len(), 3);
    }

    #[tokio::test]
    async fn no_match_returns_empty() {
        let storage = InMemoryStorage::new();
        seed(&storage, "u", &["alpha", "beta"]).await;

        let results = retrieve(&storage, "u", "nothing matches", 10)
            .await
            .unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn retrieved_memories_have_last_accessed_updated() {
        let storage = InMemoryStorage::new();
        seed(&storage, "u", &["matters"]).await;

        // Before retrieve, last_accessed is None.
        let before = storage.query(&Query::for_scope("u")).await.unwrap();
        assert!(before[0].last_accessed.is_none());

        // After retrieve, it should be set.
        let _ = retrieve(&storage, "u", "matters", 10).await.unwrap();

        let after = storage.query(&Query::for_scope("u")).await.unwrap();
        assert!(
            after[0].last_accessed.is_some(),
            "retrieve must update last_accessed (recall-frequency signal)"
        );
    }

    #[test]
    fn sanitizer_passes_short_queries_unchanged() {
        // Anything ≤ SAFE_QUERY_LENGTH is byte-identical to the input.
        // The 199-char case is the worst-case "just under threshold."
        for input in [
            "",
            "color",
            "what is the favorite color of the user",
            &"x".repeat(199),
        ] {
            let out = sanitize_query(input);
            assert_eq!(&*out, input, "input under threshold must pass through");
            assert!(
                matches!(out, Cow::Borrowed(_)),
                "no allocation for short input"
            );
        }
    }

    #[test]
    fn sanitizer_strips_long_prefix_to_trailing_question() {
        // The poster-child case: agent prepended a fat system prompt to a
        // short trailing question. The sanitizer should isolate the
        // question. mempalace's measurement says without this, recall
        // collapses from 89.8% to 1.0% on R@10.
        let prefix = "You are an extremely helpful assistant. ".repeat(100);
        let question = "What is the user's favorite color?";
        let bloated = format!("{prefix}{question}");

        let out = sanitize_query(&bloated);
        assert_eq!(&*out, question, "must isolate trailing question");
    }

    #[test]
    fn sanitizer_falls_back_to_last_sentence_when_no_question() {
        // No '?' anywhere — fall back to the last terminator-bounded
        // sentence. The trailing sentence here is the one we care about.
        let prefix = "System prompt blah blah. ".repeat(50);
        let target = "User mentioned they like blue.";
        let bloated = format!("{prefix}{target}");

        let out = sanitize_query(&bloated);
        assert_eq!(&*out, target);
    }

    /// End-to-end: extract three messages, then retrieve with a query.
    /// Top result should be the one most relevant to the query keyword.
    #[tokio::test]
    async fn end_to_end_extract_then_retrieve() {
        use crate::extract::extract;
        use crate::llm::MockLlmClient;

        let storage = InMemoryStorage::new();
        let llm = MockLlmClient::new(vec![
            "User prefers dark mode.".into(),
            "User's birthday is March 12.".into(),
            "User loves spicy food.".into(),
        ]);

        extract(&storage, &llm, "m", "u", "I prefer dark mode")
            .await
            .unwrap();
        extract(&storage, &llm, "m", "u", "March 12 is when I was born")
            .await
            .unwrap();
        extract(&storage, &llm, "m", "u", "I love spicy food")
            .await
            .unwrap();

        // Three memories saved.
        let all = retrieve(&storage, "u", "", 10).await.unwrap();
        assert_eq!(all.len(), 3);

        // Retrieve by keyword: only the relevant one comes back.
        let results = retrieve(&storage, "u", "dark", 10).await.unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].content.contains("dark mode"));
    }

    /// M8b-E done-when: a 4-doc corpus where the exact-keyword match
    /// and the semantic-only match are different rows. Hybrid recall
    /// must surface both within the top-k regardless of query phrasing.
    ///
    /// The InMemoryStorage's `search_by_embedding` returns Empty (no
    /// vector index), so this test exercises the lexical channel
    /// only. The Postgres-side hybrid path is exercised by the
    /// pgvector smoke tests in `storage::postgres::tests`. To exercise
    /// the merge logic with vector contributions in-process, see
    /// `merge_by_id_combines_vec_and_bm25_contributions` below.
    #[tokio::test]
    async fn hybrid_recall_returns_lexical_match_in_top_k() {
        use crate::llm::MockEmbedder;

        let storage = InMemoryStorage::new();
        let docs = [
            // Exact keyword match for the query "blue car".
            "Owner drives a blue car",
            // Semantically related but no shared keywords.
            "The vehicle is azure-coloured",
            // Off-topic.
            "Pasta tastes great",
            "The weather is sunny today",
        ];
        for content in docs {
            storage.save(Memory::new("u", content)).await.unwrap();
        }

        // Mock embedder: emits a canned 8-d query vector. The
        // InMemoryStorage's vector channel returns Empty regardless,
        // so this exercises the lexical channel only.
        let embedder = MockEmbedder::new(vec![vec![0.1_f32; 8]], 8);
        let cfg = RetrieveConfig {
            limit: 4,
            ..RetrieveConfig::default()
        };

        let results = retrieve_hybrid(&storage, &embedder, "u", "blue car", &cfg)
            .await
            .unwrap();

        // The exact-keyword doc must be in top-k.
        assert!(
            results
                .iter()
                .any(|m| m.content == "Owner drives a blue car"),
            "exact-keyword match must appear in top-k; got: {:?}",
            results.iter().map(|m| &m.content).collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn hybrid_recall_touches_returned_rows() {
        use crate::llm::MockEmbedder;

        let storage = InMemoryStorage::new();
        storage
            .save(Memory::new("u", "blue car parked outside"))
            .await
            .unwrap();

        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]], 4);
        let cfg = RetrieveConfig::default();
        let results = retrieve_hybrid(&storage, &embedder, "u", "blue", &cfg)
            .await
            .unwrap();
        assert_eq!(results.len(), 1);

        let after = storage.query(&Query::for_scope("u")).await.unwrap();
        assert!(
            after[0].last_accessed.is_some(),
            "hybrid recall must touch returned rows"
        );
    }

    #[test]
    fn merge_by_id_combines_vec_and_bm25_contributions() {
        // Two separate result lists with one row in common.
        // Verify the RRF + cosine re-score correctly mixes
        // contributions from both channels and the leader is the
        // row that scores highly on BOTH.
        let on_both = Memory::new("u", "blue car");
        let vec_only = Memory::new("u", "azure vehicle");
        let bm25_only = Memory::new("u", "the blue thing is here");

        let vec_results = vec![
            (on_both.clone(), 0.9),  // strong cosine, rank 0
            (vec_only.clone(), 0.7), // medium cosine, rank 1
        ];
        let bm25_results = vec![
            (on_both.clone(), 5.0),   // strong BM25, rank 0
            (bm25_only.clone(), 3.0), // medium BM25, rank 1
        ];

        let cfg = RetrieveConfig::default();
        let merged = merge_by_id(vec_results, bm25_results, &cfg);
        assert_eq!(merged.len(), 3);
        // The row hit by both channels should rank first.
        assert_eq!(merged[0].0.id, on_both.id);
    }

    #[test]
    fn merge_by_id_rrf_only_when_cosine_zero() {
        // A row hit only via BM25 still ranks via its RRF component
        // even with cosine_weight set high, because cosine is 0 for
        // BM25-only hits.
        let bm25_only = Memory::new("u", "exact keyword phrase");

        let merged = merge_by_id(
            vec![],
            vec![(bm25_only.clone(), 4.2)],
            &RetrieveConfig::default(),
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].0.id, bm25_only.id);
    }

    #[test]
    fn retrieve_config_defaults_match_documented_values() {
        // Locks the documented contract: RRF k=60, 0.7 RRF / 0.3 cosine,
        // limit 10, candidate multiplier 3. Changing these is a
        // deliberate breaking change that requires updating the public
        // docs.
        let cfg = RetrieveConfig::default();
        assert_eq!(cfg.limit, 10);
        assert!((cfg.rrf_k - 60.0).abs() < 1e-9);
        assert!((cfg.rrf_weight - 0.7).abs() < 1e-9);
        assert!((cfg.cosine_weight - 0.3).abs() < 1e-9);
        assert_eq!(cfg.candidate_multiplier, 3);
    }

    #[test]
    fn tune_for_intent_temporal_biases_toward_lexical() {
        // Temporal queries: smaller cosine weight, larger candidate pool.
        // Other knobs (limit, rrf_k) untouched.
        let base = RetrieveConfig::default();
        let tuned = tune_for_intent(&base, QueryIntent::Temporal);
        assert!(tuned.cosine_weight < base.cosine_weight);
        assert!(tuned.rrf_weight > base.rrf_weight);
        assert!(tuned.candidate_multiplier >= 5);
        assert_eq!(tuned.limit, base.limit);
        assert!((tuned.rrf_k - base.rrf_k).abs() < 1e-9);
    }

    #[test]
    fn tune_for_intent_non_temporal_passes_through() {
        let base = RetrieveConfig::default();
        for intent in [QueryIntent::Entity, QueryIntent::Event, QueryIntent::General] {
            let tuned = tune_for_intent(&base, intent);
            assert!((tuned.rrf_weight - base.rrf_weight).abs() < 1e-9);
            assert!((tuned.cosine_weight - base.cosine_weight).abs() < 1e-9);
            assert_eq!(tuned.candidate_multiplier, base.candidate_multiplier);
        }
    }

    #[test]
    fn tune_for_intent_preserves_user_candidate_multiplier_floor() {
        // If the user already configured a high candidate_multiplier,
        // the temporal tune doesn't shrink it.
        let mut base = RetrieveConfig::default();
        base.candidate_multiplier = 10;
        let tuned = tune_for_intent(&base, QueryIntent::Temporal);
        assert_eq!(tuned.candidate_multiplier, 10);
    }

    /// Helper for the boost tests — builds a fixed-score candidate list
    /// in the order it appears, mimicking what `merge_by_id` would
    /// hand to the boost stage.
    fn boost_candidates(items: &[(Memory, f64)]) -> Vec<(Memory, f64)> {
        items.to_vec()
    }

    #[test]
    fn apply_boosts_promotes_proper_noun_match() {
        // Query mentions "Alice"; one memory shares the name, the other
        // does not. After boosts, the Alice memory should rank ahead of
        // the rival even though it started with a lower score.
        let alice = Memory::new("u", "Alice mentioned she likes hiking");
        let bob = Memory::new("u", "Bob mentioned he likes climbing");

        let candidates = boost_candidates(&[
            (bob.clone(), 0.80), // higher pre-boost score
            (alice.clone(), 0.70),
        ]);

        let cfg = RetrieveConfig::default();
        let boosted = apply_question_signal_boosts("What did Alice say?", candidates, &cfg);

        assert_eq!(
            boosted[0].0.id,
            alice.id,
            "Alice memory must lead after proper-noun boost (got order: {:?})",
            boosted
                .iter()
                .map(|(m, s)| (&m.content, *s))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn apply_boosts_promotes_quoted_phrase() {
        // Query contains an exact quoted title; only one memory contains
        // it verbatim. Even with a much weaker pre-boost score the
        // quoted-phrase boost (×1.40) plus keyword overlap on "book"
        // should be enough to flip the order.
        let with_quote = Memory::new("u", "I just finished reading Finding Freedom last night");
        let without = Memory::new("u", "Just finished a different book about gardening");

        let candidates = boost_candidates(&[
            (without.clone(), 0.90),    // higher pre-boost score
            (with_quote.clone(), 0.65), // lower pre-boost score
        ]);

        let cfg = RetrieveConfig::default();
        let boosted = apply_question_signal_boosts(
            r#"Did the user mention "Finding Freedom" recently?"#,
            candidates,
            &cfg,
        );

        assert_eq!(
            boosted[0].0.id,
            with_quote.id,
            "quoted-phrase match must win (got order: {:?})",
            boosted
                .iter()
                .map(|(m, s)| (&m.content, *s))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn apply_boosts_keyword_overlap() {
        // Query shares non-stopword tokens with one memory but not the
        // other. The shared-keyword memory should overtake the higher-
        // scoring rival once the +0.10/match boost lands. Use 4 shared
        // content tokens (well above the cap-of-5 ceiling).
        let shared_keywords = Memory::new("u", "user prefers spicy ramen with extra garlic");
        let neutral = Memory::new("u", "weather is mild and the train is on time");

        let candidates = boost_candidates(&[
            (neutral.clone(), 0.85),
            (shared_keywords.clone(), 0.65),
        ]);

        let cfg = RetrieveConfig::default();
        let boosted = apply_question_signal_boosts(
            "what spicy ramen with garlic does the user prefer",
            candidates,
            &cfg,
        );

        assert_eq!(
            boosted[0].0.id,
            shared_keywords.id,
            "keyword-overlap memory must lead (got order: {:?})",
            boosted
                .iter()
                .map(|(m, s)| (&m.content, *s))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn apply_boosts_no_op_on_query_with_no_signals() {
        // A pure-stopword/single-word query like "what" yields zero
        // proper nouns, zero quoted phrases, and zero non-stopword
        // tokens. The boost stage must return candidates byte-identical
        // (and rank-stable) — no scores changed, no order swap.
        let a = Memory::new("u", "Alice mentioned hiking");
        let b = Memory::new("u", "Bob loves climbing");

        let candidates = boost_candidates(&[(a.clone(), 0.90), (b.clone(), 0.50)]);
        let cfg = RetrieveConfig::default();
        let boosted = apply_question_signal_boosts("what", candidates, &cfg);

        assert_eq!(boosted.len(), 2);
        assert_eq!(boosted[0].0.id, a.id);
        assert!((boosted[0].1 - 0.90).abs() < 1e-9, "score must be unchanged");
        assert_eq!(boosted[1].0.id, b.id);
        assert!((boosted[1].1 - 0.50).abs() < 1e-9, "score must be unchanged");
    }

    #[test]
    fn extract_proper_nouns_filters_not_names() {
        // Cap-words on the NOT_NAMES list must NOT come out as proper
        // nouns even though the regex matches them. Only "Alice" and
        // "Tokyo" should survive from this stew.
        let names = extract_proper_nouns("Recently Monday Alice flew to Tokyo");
        assert!(names.contains("alice"));
        assert!(names.contains("tokyo"));
        assert!(!names.contains("recently"));
        assert!(!names.contains("monday"));
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn extract_quoted_phrases_returns_inner_text() {
        // Both ASCII and curly quotes are recognised. Output is
        // lowercased and trimmed of empty matches.
        let q = extract_quoted_phrases(r#"Did she say "Hello" or "World"?"#);
        assert_eq!(q.len(), 2);
        assert!(q.contains(&"hello".to_string()));
        assert!(q.contains(&"world".to_string()));

        // No quotes ⇒ empty list.
        assert!(extract_quoted_phrases("no quotes here").is_empty());
    }
}
