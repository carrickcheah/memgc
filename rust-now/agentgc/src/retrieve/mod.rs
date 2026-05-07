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
pub mod expansion;
pub mod intent;
pub use bm25::{Bm25Scorer, CorpusStats, bm25_sigmoid, tokenize};
pub use expansion::{expand_query, sanitize_expansion_output, sanitize_query_for_prompt};
pub use intent::{QueryIntent, classify};

use crate::llm::{EmbedError, Embedder, LlmClient};
use crate::memory::{Memory, Query};
use crate::storage::{Storage, StorageError};
use chrono::Utc;
use futures::future::join_all;
use std::borrow::Cow;
use std::collections::HashMap;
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
        session_date_after: None,
        session_date_before: None,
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
/// Each result is paired with its final fused score (the same scalar
/// that drove the rank order — `rrf_weight · normalized_rrf +
/// cosine_weight · cosine`). Callers that only need the ordering can
/// drop the score; callers (like the Python benchmark adapter) that
/// surface a numeric "how confident is this hit" use it directly.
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
) -> Result<Vec<(Memory, f64)>>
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
    let limited: Vec<(Memory, f64)> = merged.into_iter().take(tuned.limit).collect();

    // Touch every returned row — same recall-frequency contract as
    // `retrieve()`. Failures here are best-effort, not correctness.
    let now = Utc::now();
    for (memory, _) in &limited {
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
/// Returns each surviving memory paired with its final fused score so
/// callers (e.g. the Python adapter) can surface a real ranking
/// confidence instead of synthesising one from rank position.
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

/// Multi-query hybrid recall (Phase 4).
///
/// Generates 2-3 query rewrites via the LLM (see
/// [`expansion::expand_query`]), runs [`retrieve_hybrid`] against each
/// concurrently, and fuses every result list via N-list RRF
/// ([`merge_by_id_n`]) before returning the top-k.
///
/// **Opt-in slow path.** Each call adds 500 ms - 2 s of LLM latency
/// (one expansion round-trip) plus the cost of N-1 extra hybrid
/// retrievals. Use this when recall matters more than latency
/// (LongMemEval, exhaustive search). For the fast path, call
/// [`retrieve_hybrid`] directly — it is unchanged.
///
/// Pipeline:
/// 1. Sanitize the user's query for the LLM call.
/// 2. Ask the LLM for 2 rewrites (graceful fallback to original-only
///    if the LLM errors or the query is too short).
/// 3. Dispatch all hybrid retrievals concurrently via
///    `futures::future::join_all`.
/// 4. Fuse the per-query result lists with N-list RRF: each memory
///    accumulates `1 / (rrf_k + rank)` across every list it appears
///    in, so a memory that consistently ranks in the top of *any*
///    rewrite's results outranks one that scores high in only one.
/// 5. Touch every returned row (recall-frequency signal).
pub async fn retrieve_hybrid_expanded<S, E, L>(
    storage: &S,
    embedder: &E,
    llm: &L,
    model: &str,
    scope: &str,
    query_text: &str,
    config: &RetrieveConfig,
) -> Result<Vec<Memory>>
where
    S: Storage,
    E: Embedder,
    L: LlmClient,
{
    let queries = expand_query(llm, model, query_text).await;

    // Dispatch every hybrid call concurrently. Each one runs the
    // existing intent-tuned + RRF + cosine-rerank pipeline. Errors
    // bubble up — the caller may want to retry with a smaller
    // candidate pool, and silently swallowing them would mask
    // network failures during the LLM-heavy expanded path.
    let hybrid_calls = queries
        .iter()
        .map(|q| retrieve_hybrid_ranked(storage, embedder, scope, q, config));
    let per_query: Vec<Vec<(Memory, f64)>> = join_all(hybrid_calls)
        .await
        .into_iter()
        .collect::<Result<Vec<_>>>()?;

    let merged = merge_by_id_n(per_query, config);
    let limited: Vec<Memory> = merged.into_iter().take(config.limit).collect();

    // Same recall-frequency contract as `retrieve_hybrid`. Failures
    // here are best-effort, not correctness — see the comment on
    // `Storage::touch`.
    let now = Utc::now();
    for memory in &limited {
        let _ = storage.touch(memory.id, now).await;
    }

    Ok(limited)
}

/// Hybrid retrieval that returns the ranked memory list without
/// touching `last_accessed`. Used by [`retrieve_hybrid_expanded`]:
/// the multi-query caller touches the *fused* top-k once, not the
/// unioned candidate pool from every rewrite.
///
/// Identical to the body of [`retrieve_hybrid`] sans the `touch()`
/// loop and the trim to `config.limit` (the fuser does the trim
/// across all lists).
async fn retrieve_hybrid_ranked<S, E>(
    storage: &S,
    embedder: &E,
    scope: &str,
    query_text: &str,
    config: &RetrieveConfig,
) -> Result<Vec<(Memory, f64)>>
where
    S: Storage,
    E: Embedder,
{
    let sanitized = sanitize_query(query_text);
    let intent = classify(&sanitized);
    let tuned = tune_for_intent(config, intent);

    let mut q_embeds = embedder.embed(vec![sanitized.clone().into_owned()]).await?;
    let q_embed = q_embeds.pop().ok_or(RetrieveError::EmptyEmbedding)?;

    let candidate_n = tuned
        .limit
        .saturating_mul(tuned.candidate_multiplier)
        .max(1);

    let vec_fut = storage.search_by_embedding(scope, &q_embed, candidate_n);
    let bm25_fut = storage.search_by_text(scope, &sanitized, candidate_n);
    let (vec_results, bm25_results) = tokio::join!(vec_fut, bm25_fut);

    Ok(merge_by_id(vec_results?, bm25_results?, &tuned))
}

/// Fuse N ranked result lists via Reciprocal Rank Fusion.
///
/// Each input list is treated as one channel: a memory accumulates
/// `1 / (rrf_k + rank)` for every list it appears in, where `rank`
/// is its 1-based position within that list. The summed RRF is the
/// final ordering signal; lists are fused in descending order.
///
/// Per-list scores arrive on each `(Memory, f64)` tuple but are
/// deliberately discarded by this fuser. Each list comes from
/// [`retrieve_hybrid_ranked`] already-reranked — its rank ordering
/// already incorporates the cosine signal for that particular query
/// phrasing. Re-applying cosine across lists would double-count it,
/// and cosine scores from different rewrites use different query
/// embeddings so they aren't directly comparable.
///
/// Memories that surface in *more* lists rank higher — that's the
/// whole point of multi-query expansion: a memory that's relevant
/// to every phrasing of the question is more likely to be the
/// answer than one that surfaces for only one rewrite.
pub fn merge_by_id_n(
    per_query: Vec<Vec<(Memory, f64)>>,
    config: &RetrieveConfig,
) -> Vec<Memory> {
    let mut by_id: HashMap<Uuid, (Memory, f64)> = HashMap::new();

    for list in per_query {
        for (rank, (m, _score)) in list.into_iter().enumerate() {
            let rrf = 1.0 / (config.rrf_k + (rank + 1) as f64);
            let entry = by_id.entry(m.id).or_insert_with(|| (m.clone(), 0.0));
            entry.1 += rrf;
        }
    }

    let mut combined: Vec<(Memory, f64)> = by_id.into_values().collect();
    combined.sort_by(|a, b| b.1.total_cmp(&a.1));
    combined.into_iter().map(|(m, _)| m).collect()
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
                .any(|(m, _)| m.content == "Owner drives a blue car"),
            "exact-keyword match must appear in top-k; got: {:?}",
            results.iter().map(|(m, _)| &m.content).collect::<Vec<_>>()
        );
        // Every surviving row carries a finite score.
        for (_, score) in &results {
            assert!(score.is_finite(), "score must be finite, got {score}");
        }
        // Top result must score ≥ everything else (sorted by score desc).
        for window in results.windows(2) {
            assert!(window[0].1 >= window[1].1);
        }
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
        // Scores monotonically descend.
        for window in merged.windows(2) {
            assert!(window[0].1 >= window[1].1);
        }
        // The dual-hit row must score strictly higher than either
        // single-channel survivor — otherwise the RRF + cosine blend
        // collapsed and the test no longer pins what it claims to.
        assert!(merged[0].1 > merged[1].1);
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
        // The score equals rrf_weight (1.0 norm RRF * 0.7 weight) since
        // there's only one row in the channel and cosine is 0.
        assert!((merged[0].1 - 0.7).abs() < 1e-9);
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

    // ── Phase 4: multi-query expansion + N-list RRF ────────────────

    #[test]
    fn merge_by_id_n_promotes_memory_appearing_in_multiple_lists() {
        // A memory that ranks well in every rewrite's results should
        // outrank a memory that only surfaces in one — that's the
        // whole point of multi-query expansion. Place the same memory
        // at the top of two of three rewrites.
        let in_all = Memory::new("u", "Alice last day at Google");
        let only_in_first = Memory::new("u", "Bob's tenure at Microsoft");
        let only_in_third = Memory::new("u", "Carol promoted at Amazon");

        let list_a = vec![(in_all.clone(), 0.0), (only_in_first.clone(), 0.0)];
        let list_b = vec![(in_all.clone(), 0.0)];
        let list_c = vec![(in_all.clone(), 0.0), (only_in_third.clone(), 0.0)];

        let merged = merge_by_id_n(vec![list_a, list_b, list_c], &RetrieveConfig::default());
        assert_eq!(merged.len(), 3);
        assert_eq!(
            merged[0].id, in_all.id,
            "memory in all 3 lists must win the fusion"
        );
    }

    #[test]
    fn merge_by_id_n_handles_empty_input() {
        let merged = merge_by_id_n(Vec::new(), &RetrieveConfig::default());
        assert!(merged.is_empty());
    }

    #[test]
    fn merge_by_id_n_handles_single_list() {
        // Degenerate case: one rewrite (or expansion fell back). The
        // output preserves the original ranking — no re-shuffling.
        let a = Memory::new("u", "first");
        let b = Memory::new("u", "second");
        let c = Memory::new("u", "third");
        let list = vec![(a.clone(), 0.0), (b.clone(), 0.0), (c.clone(), 0.0)];
        let merged = merge_by_id_n(vec![list], &RetrieveConfig::default());
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].id, a.id);
        assert_eq!(merged[1].id, b.id);
        assert_eq!(merged[2].id, c.id);
    }

    #[tokio::test]
    async fn retrieve_hybrid_expanded_round_trips_with_mock_llm_and_embedder() {
        use crate::llm::{MockEmbedder, MockLlmClient};

        let storage = InMemoryStorage::new();
        let docs = [
            "Owner drives a blue car",
            "The vehicle is azure-coloured",
            "Pasta tastes great",
        ];
        for content in docs {
            storage.save(Memory::new("u", content)).await.unwrap();
        }

        // LLM emits 2 rewrites for "What color is the car?".
        let llm =
            MockLlmClient::with_response("blue automobile colour\nvehicle paint shade owned");
        // 3 query embeddings will be requested (original + 2
        // rewrites). MockEmbedder returns canned vectors in order.
        let embedder = MockEmbedder::new(
            vec![vec![0.1; 8], vec![0.2; 8], vec![0.3; 8]],
            8,
        );
        let cfg = RetrieveConfig {
            limit: 3,
            ..RetrieveConfig::default()
        };

        let results = retrieve_hybrid_expanded(
            &storage,
            &embedder,
            &llm,
            "test-model",
            "u",
            "What color is the car?",
            &cfg,
        )
        .await
        .unwrap();

        assert!(!results.is_empty(), "expanded retrieve must surface hits");
        assert!(
            results
                .iter()
                .any(|m| m.content == "Owner drives a blue car"),
            "exact-keyword match should appear in the fused top-k; got: {:?}",
            results.iter().map(|m| &m.content).collect::<Vec<_>>()
        );
        // One LLM call (the rewrite) — not one per rewrite.
        assert_eq!(llm.call_count(), 1, "expansion should make exactly one LLM call");
    }

    #[tokio::test]
    async fn retrieve_hybrid_expanded_falls_back_when_llm_errors() {
        // Empty response queue → MockLlmClient errors → expand_query
        // falls back to [original]. The expanded retrieve still
        // returns results because the fallback path runs the hybrid
        // call exactly once against the original query.
        use crate::llm::{MockEmbedder, MockLlmClient};

        let storage = InMemoryStorage::new();
        storage
            .save(Memory::new("u", "blue car parked outside"))
            .await
            .unwrap();

        let llm = MockLlmClient::new(vec![]);
        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]], 4);
        let cfg = RetrieveConfig::default();

        let results = retrieve_hybrid_expanded(
            &storage, &embedder, &llm, "test-model", "u", "blue car", &cfg,
        )
        .await
        .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].content, "blue car parked outside");
    }

    #[tokio::test]
    async fn retrieve_hybrid_expanded_touches_returned_rows() {
        use crate::llm::{MockEmbedder, MockLlmClient};

        let storage = InMemoryStorage::new();
        storage
            .save(Memory::new("u", "blue car parked outside"))
            .await
            .unwrap();

        // Short query → expand_query skips the LLM and returns
        // [original] only, which means one embedder call.
        let llm = MockLlmClient::new(vec![]);
        let embedder = MockEmbedder::new(vec![vec![0.0_f32; 4]], 4);
        let cfg = RetrieveConfig::default();

        let results = retrieve_hybrid_expanded(
            &storage, &embedder, &llm, "test-model", "u", "blue", &cfg,
        )
        .await
        .unwrap();
        assert_eq!(results.len(), 1);

        let after = storage.query(&Query::for_scope("u")).await.unwrap();
        assert!(
            after[0].last_accessed.is_some(),
            "expanded recall must touch fused returned rows"
        );
    }

    #[tokio::test]
    async fn retrieve_hybrid_expanded_propagates_embed_errors() {
        // The embedder runs out of canned vectors after 1 call but
        // expansion produced 3 queries → second hybrid call fails on
        // empty embedding. The error must surface, not be swallowed.
        use crate::llm::{MockEmbedder, MockLlmClient};

        let storage = InMemoryStorage::new();
        storage.save(Memory::new("u", "anything")).await.unwrap();

        let llm = MockLlmClient::with_response("rewrite one\nrewrite two");
        // Only 1 vector for 3 expected calls.
        let embedder = MockEmbedder::new(vec![vec![0.1_f32; 4]], 4);
        let cfg = RetrieveConfig::default();

        let result = retrieve_hybrid_expanded(
            &storage,
            &embedder,
            &llm,
            "test-model",
            "u",
            "What is the meaning of life today?",
            &cfg,
        )
        .await;
        assert!(result.is_err(), "embedder shortage must propagate");
    }

    #[test]
    fn original_merge_by_id_signature_unchanged() {
        // Fix #1+#3 widened the contract: `merge_by_id(vec, bm25, cfg)
        // -> Vec<(Memory, f64)>` so callers can surface real fused
        // scores instead of synthetic rank-based ones. Lock the surface
        // so future refactors can't silently break it.
        let m = Memory::new("u", "x");
        let _: Vec<(Memory, f64)> = merge_by_id(
            vec![(m.clone(), 0.5)],
            vec![(m.clone(), 1.0)],
            &RetrieveConfig::default(),
        );
    }
}
