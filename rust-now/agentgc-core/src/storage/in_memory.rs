//! Process-local in-memory storage. For tests and quick demos only —
//! drops everything on process exit. Not suitable for production.

use crate::memory::{Memory, Query};
use crate::storage::{Result, Storage};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

/// A `HashMap<Uuid, Memory>` behind a `Mutex`. Critical sections are tiny
/// (insert / lookup / remove), so a `std::sync::Mutex` is fine even though
/// the trait is async — we never `await` while holding the lock.
#[derive(Default)]
pub struct InMemoryStorage {
    inner: Mutex<HashMap<Uuid, Memory>>,
}

impl InMemoryStorage {
    /// New empty storage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Centralized lock acquisition. Lets callers stay single-line and
    /// keeps the poison-policy in one spot if we ever swap out the mutex
    /// (e.g. to `parking_lot`).
    fn map(&self) -> MutexGuard<'_, HashMap<Uuid, Memory>> {
        self.inner.lock().expect("storage mutex poisoned")
    }
}

impl Storage for InMemoryStorage {
    async fn save(&self, memory: Memory) -> Result<()> {
        self.map().insert(memory.id, memory);
        Ok(())
    }

    async fn query(&self, query: &Query) -> Result<Vec<Memory>> {
        let g = self.map();

        // Hoist the lowercase needle out of the per-row loop.
        let needle = query.text.as_deref().map(str::to_lowercase);

        let mut results: Vec<Memory> = g
            .values()
            .filter(|m| m.scope == query.scope)
            .filter(|m| query.tags.is_empty() || query.tags.iter().any(|t| m.tags.contains(t)))
            .filter(|m| match &needle {
                None => true,
                Some(n) => m.content.to_lowercase().contains(n),
            })
            .cloned()
            .collect();

        // `total_cmp` gives a deterministic order even for NaN / infinity.
        // The construction-time `with_importance` clamp prevents these in
        // normal use; this is defense-in-depth so a rogue value never
        // silently scrambles retrieval order.
        results.sort_by(|a, b| {
            b.importance
                .total_cmp(&a.importance)
                .then(b.created_at.cmp(&a.created_at))
        });

        Ok(results
            .into_iter()
            .skip(query.offset)
            .take(query.limit)
            .collect())
    }

    async fn delete(&self, id: Uuid) -> Result<()> {
        self.map().remove(&id);
        Ok(())
    }

    async fn touch(&self, id: Uuid, at: DateTime<Utc>) -> Result<()> {
        if let Some(m) = self.map().get_mut(&id) {
            m.last_accessed = Some(at);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_with_tags(scope: &str, content: &str, tags: &[&str]) -> Memory {
        let mut m = Memory::new(scope, content);
        m.tags = tags.iter().map(|s| s.to_string()).collect();
        m
    }

    #[tokio::test]
    async fn save_and_query_round_trip() {
        let storage = InMemoryStorage::new();
        let m = Memory::new("user:alice", "loves blue");
        let id = m.id;
        storage.save(m).await.unwrap();

        let results = storage
            .query(&Query::for_scope("user:alice"))
            .await
            .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, id);
        assert_eq!(results[0].content, "loves blue");
    }

    #[tokio::test]
    async fn scope_isolation() {
        let storage = InMemoryStorage::new();
        storage
            .save(Memory::new("alice", "secret a"))
            .await
            .unwrap();
        storage.save(Memory::new("bob", "secret b")).await.unwrap();

        let alice = storage.query(&Query::for_scope("alice")).await.unwrap();
        let bob = storage.query(&Query::for_scope("bob")).await.unwrap();

        assert_eq!(alice.len(), 1);
        assert_eq!(bob.len(), 1);
        assert_eq!(alice[0].content, "secret a");
        assert_eq!(bob[0].content, "secret b");
    }

    #[tokio::test]
    async fn delete_removes_memory() {
        let storage = InMemoryStorage::new();
        let m = Memory::new("u", "x");
        let id = m.id;
        storage.save(m).await.unwrap();
        storage.delete(id).await.unwrap();

        let results = storage.query(&Query::for_scope("u")).await.unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn delete_missing_id_is_silent() {
        // Mirror SQL DELETE semantics: a missing id is a no-op, not an error.
        let storage = InMemoryStorage::new();
        let result = storage.delete(Uuid::now_v7()).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn save_is_upsert() {
        let storage = InMemoryStorage::new();
        let original = Memory::new("u", "original");
        let id = original.id;
        storage.save(original).await.unwrap();

        let mut updated = Memory::new("u", "updated");
        updated.id = id;
        storage.save(updated).await.unwrap();

        let results = storage.query(&Query::for_scope("u")).await.unwrap();
        assert_eq!(results.len(), 1, "upsert must not create duplicates");
        assert_eq!(results[0].content, "updated");
    }

    #[tokio::test]
    async fn keyword_search_is_case_insensitive() {
        let storage = InMemoryStorage::new();
        storage
            .save(Memory::new("u", "Loves Blue Cars"))
            .await
            .unwrap();
        storage
            .save(Memory::new("u", "hates green pasta"))
            .await
            .unwrap();

        let q = Query {
            text: Some("blue".into()),
            ..Query::for_scope("u")
        };
        let blue = storage.query(&q).await.unwrap();
        assert_eq!(blue.len(), 1);
        assert!(blue[0].content.contains("Blue"));
    }

    #[tokio::test]
    async fn tag_filter_matches_any_overlap() {
        let storage = InMemoryStorage::new();
        storage
            .save(mk_with_tags("u", "a", &["color"]))
            .await
            .unwrap();
        storage
            .save(mk_with_tags("u", "b", &["food"]))
            .await
            .unwrap();
        storage
            .save(mk_with_tags("u", "c", &["color", "food"]))
            .await
            .unwrap();

        let q = Query {
            tags: vec!["color".into()],
            ..Query::for_scope("u")
        };
        let results = storage.query(&q).await.unwrap();
        let mut contents: Vec<&str> = results.iter().map(|m| m.content.as_str()).collect();
        contents.sort_unstable();
        assert_eq!(contents, ["a", "c"]);
    }

    #[tokio::test]
    async fn combined_text_and_tag_filter_is_and() {
        // When `text` and `tags` are both set, only rows matching BOTH
        // are returned. This is the documented contract on `Query` and
        // M4 `retrieve()` relies on it. Future SQL adapters must behave
        // the same way.
        let storage = InMemoryStorage::new();
        storage
            .save(mk_with_tags("u", "blue dog", &["pet"]))
            .await
            .unwrap();
        storage
            .save(mk_with_tags("u", "blue car", &["vehicle"]))
            .await
            .unwrap();
        storage
            .save(mk_with_tags("u", "red dog", &["pet"]))
            .await
            .unwrap();

        let q = Query {
            text: Some("blue".into()),
            tags: vec!["pet".into()],
            ..Query::for_scope("u")
        };
        let results = storage.query(&q).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].content, "blue dog");
    }

    #[tokio::test]
    async fn pagination_pages_are_disjoint() {
        let storage = InMemoryStorage::new();
        for i in 0..5 {
            let mut m = Memory::new("u", format!("m{i}"));
            m.importance = f64::from(i) / 10.0;
            storage.save(m).await.unwrap();
        }

        let page1 = storage
            .query(&Query {
                limit: 2,
                offset: 0,
                ..Query::for_scope("u")
            })
            .await
            .unwrap();
        let page2 = storage
            .query(&Query {
                limit: 2,
                offset: 2,
                ..Query::for_scope("u")
            })
            .await
            .unwrap();

        assert_eq!(page1.len(), 2);
        assert_eq!(page2.len(), 2);
        let ids1: std::collections::HashSet<Uuid> = page1.iter().map(|m| m.id).collect();
        let ids2: std::collections::HashSet<Uuid> = page2.iter().map(|m| m.id).collect();
        assert!(ids1.is_disjoint(&ids2));
    }

    #[tokio::test]
    async fn empty_scope_query_returns_empty() {
        let storage = InMemoryStorage::new();
        let results = storage.query(&Query::for_scope("nobody")).await.unwrap();
        assert!(results.is_empty());
    }

    #[tokio::test]
    async fn batch_save_persists_all() {
        let storage = InMemoryStorage::new();
        let memories: Vec<Memory> = (0..3).map(|i| Memory::new("u", format!("m{i}"))).collect();
        storage.batch_save(memories).await.unwrap();

        let results = storage.query(&Query::for_scope("u")).await.unwrap();
        assert_eq!(results.len(), 3);
    }

    #[tokio::test]
    async fn results_sorted_by_importance_desc() {
        let storage = InMemoryStorage::new();
        let mut a = Memory::new("u", "low");
        a.importance = 0.1;
        let mut b = Memory::new("u", "high");
        b.importance = 0.9;
        let mut c = Memory::new("u", "mid");
        c.importance = 0.5;

        storage.save(a).await.unwrap();
        storage.save(b).await.unwrap();
        storage.save(c).await.unwrap();

        let results = storage.query(&Query::for_scope("u")).await.unwrap();
        assert_eq!(results[0].content, "high");
        assert_eq!(results[1].content, "mid");
        assert_eq!(results[2].content, "low");
    }

    #[tokio::test]
    async fn touch_updates_last_accessed() {
        let storage = InMemoryStorage::new();
        let m = Memory::new("u", "x");
        let id = m.id;
        assert!(m.last_accessed.is_none());
        storage.save(m).await.unwrap();

        let now = Utc::now();
        storage.touch(id, now).await.unwrap();

        let results = storage.query(&Query::for_scope("u")).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].last_accessed, Some(now));
    }

    #[tokio::test]
    async fn touch_missing_id_is_silent() {
        // Mirror SQL UPDATE semantics for missing rows: no-op, not an error.
        let storage = InMemoryStorage::new();
        let result = storage.touch(Uuid::now_v7(), Utc::now()).await;
        assert!(result.is_ok());
    }
}
