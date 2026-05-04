//! `retrieve()` — find relevant memories for a query.
//!
//! Pure storage-side operation: no LLM call, no embedding computation in
//! v1. The Storage trait does the filtering work (scope, text, tags) and
//! we touch each result so M5's governor (and the future PromotedMemory
//! tier from Q2) can use last_accessed as a recall-frequency signal.

use crate::memory::{Memory, Query};
use crate::storage::{Storage, StorageError};
use chrono::Utc;

/// Errors `retrieve()` can return.
#[derive(Debug, thiserror::Error)]
pub enum RetrieveError {
    /// Reading from the user's storage backend failed.
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, RetrieveError>;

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
    let q = Query {
        scope: scope.to_string(),
        limit,
        offset: 0,
        tags: Vec::new(),
        text: if query_text.is_empty() {
            None
        } else {
            Some(query_text.to_string())
        },
        vector: None,
    };

    let memories = storage.query(&q).await?;

    // Update last_accessed for each retrieved row. Errors here are
    // intentionally swallowed — touching is a best-effort metric, not a
    // hard correctness invariant. If a backend's touch fails, retrieval
    // still returned correct data.
    let now = Utc::now();
    for m in &memories {
        let _ = storage.touch(m.id, now).await;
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
