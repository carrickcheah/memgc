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
pub use bm25::{Bm25Scorer, CorpusStats, bm25_sigmoid, tokenize};

use crate::memory::{Memory, Query};
use crate::storage::{Storage, StorageError};
use chrono::Utc;
use std::borrow::Cow;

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
}
