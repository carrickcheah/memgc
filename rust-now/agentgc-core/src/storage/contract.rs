//! Shared behavioral contract for every `Storage` adapter.
//!
//! Each adapter's test module calls these functions with a fresh storage
//! instance. If two adapters disagree on any contract function, the
//! suite fails for the divergent backend — that's the whole point.
//!
//! Test isolation: every contract function takes ownership of a fresh
//! `S: Storage` instance, so state never leaks between tests.

use crate::memory::{Memory, Query};
use crate::storage::{Storage, SweepConfig};
use chrono::{Duration, Utc};
use uuid::Uuid;

fn mk_with_tags(scope: &str, content: &str, tags: &[&str]) -> Memory {
    let mut m = Memory::new(scope, content);
    m.tags = tags.iter().map(|s| (*s).to_string()).collect();
    m
}

pub async fn save_and_query_round_trip<S: Storage>(storage: S) {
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

pub async fn scope_isolation<S: Storage>(storage: S) {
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

pub async fn delete_removes_memory<S: Storage>(storage: S) {
    let m = Memory::new("u", "x");
    let id = m.id;
    storage.save(m).await.unwrap();
    storage.delete(id).await.unwrap();

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert!(results.is_empty());
}

pub async fn delete_missing_id_is_silent<S: Storage>(storage: S) {
    // Mirror SQL DELETE semantics: a missing id is a no-op, not an error.
    let result = storage.delete(Uuid::now_v7()).await;
    assert!(result.is_ok());
}

pub async fn save_is_upsert<S: Storage>(storage: S) {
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

pub async fn keyword_search_is_case_insensitive<S: Storage>(storage: S) {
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

pub async fn tag_filter_matches_any_overlap<S: Storage>(storage: S) {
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

pub async fn combined_text_and_tag_filter_is_and<S: Storage>(storage: S) {
    // text + tags must AND. M4 retrieve() relies on this contract.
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

pub async fn pagination_pages_are_disjoint<S: Storage>(storage: S) {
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

pub async fn empty_scope_query_returns_empty<S: Storage>(storage: S) {
    let results = storage.query(&Query::for_scope("nobody")).await.unwrap();
    assert!(results.is_empty());
}

pub async fn batch_save_persists_all<S: Storage>(storage: S) {
    let memories: Vec<Memory> = (0..3).map(|i| Memory::new("u", format!("m{i}"))).collect();
    storage.batch_save(memories).await.unwrap();

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 3);
}

pub async fn results_sorted_by_importance_desc<S: Storage>(storage: S) {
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

pub async fn touch_updates_last_accessed<S: Storage>(storage: S) {
    let m = Memory::new("u", "x");
    let id = m.id;
    assert!(m.last_accessed.is_none());
    storage.save(m).await.unwrap();

    let now = Utc::now();
    storage.touch(id, now).await.unwrap();

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 1);
    // Adapters store timestamps with backend-specific precision (SQLite
    // INTEGER ms, etc.), so we don't compare for exact equality — we just
    // assert that something was recorded close to `now`.
    let touched = results[0].last_accessed.expect("touch should have set it");
    let diff = (touched - now).num_milliseconds().abs();
    assert!(
        diff < 1000,
        "last_accessed within 1s of touch call: diff={diff}ms"
    );
}

pub async fn touch_missing_id_is_silent<S: Storage>(storage: S) {
    // Mirror SQL UPDATE semantics for missing rows: no-op, not an error.
    let result = storage.touch(Uuid::now_v7(), Utc::now()).await;
    assert!(result.is_ok());
}

/// Helper: build a memory with explicit timestamps so sweep tests can
/// "time travel" without `tokio::time::pause`. The harness saves the row
/// directly via `Storage::save`, which is upsert and therefore preserves
/// the constructed timestamps.
fn mk_aged(scope: &str, content: &str, age: Duration) -> Memory {
    let mut m = Memory::new(scope, content);
    m.created_at = Utc::now() - age;
    m
}

pub async fn sweep_empty_storage_is_noop<S: Storage>(storage: S) {
    let stats = storage.sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(stats.decayed, 0);
    assert_eq!(stats.expired, 0);
    assert_eq!(stats.collected, 0);
}

pub async fn sweep_decays_stale_rows<S: Storage>(storage: S) {
    // A row whose only timestamp is older than `decay_after` should lose
    // `decay_amount` from its importance.
    let mut stale = mk_aged("u", "stale", Duration::days(30));
    stale.importance = 0.8;
    let id = stale.id;
    storage.save(stale).await.unwrap();

    let cfg = SweepConfig {
        decay_amount: 0.1,
        decay_after: Duration::days(7),
        enforce_ttl: false,
        gc_threshold: 0.0,
    };
    let stats = storage.sweep(&cfg).await.unwrap();
    assert_eq!(stats.decayed, 1);
    assert_eq!(stats.collected, 0);

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, id);
    assert!(
        (results[0].importance - 0.7).abs() < 1e-9,
        "0.8 - 0.1 = 0.7, got {}",
        results[0].importance
    );
}

pub async fn sweep_skips_recently_touched<S: Storage>(storage: S) {
    // A row whose `last_accessed` is recent must NOT be decayed even if
    // `created_at` is ancient — `coalesce(last_accessed, created_at)` is
    // the staleness rule.
    let mut fresh = mk_aged("u", "fresh", Duration::days(30));
    fresh.importance = 0.8;
    let id = fresh.id;
    storage.save(fresh).await.unwrap();
    storage.touch(id, Utc::now()).await.unwrap();

    let stats = storage.sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(stats.decayed, 0, "recently-touched rows must not decay");

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 1);
    assert!((results[0].importance - 0.8).abs() < 1e-9);
}

pub async fn sweep_decay_clamps_at_zero<S: Storage>(storage: S) {
    // Decay must never push importance below 0.0 — otherwise pagination
    // sort order breaks and the GC threshold check stops being monotonic.
    let mut nearly_dead = mk_aged("u", "nearly", Duration::days(30));
    nearly_dead.importance = 0.05;
    storage.save(nearly_dead).await.unwrap();

    let cfg = SweepConfig {
        decay_amount: 0.5,
        decay_after: Duration::days(7),
        // Skip phase 3 so we can observe the clamped value before the GC
        // collects it.
        enforce_ttl: false,
        gc_threshold: -1.0,
    };
    let stats = storage.sweep(&cfg).await.unwrap();
    assert_eq!(stats.decayed, 1);
    assert_eq!(stats.collected, 0);

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].importance, 0.0);
}

pub async fn sweep_expires_ttl_rows<S: Storage>(storage: S) {
    // A row created an hour ago with ttl=60s should be deleted by the
    // TTL phase. A row with no TTL should survive.
    let mut expired = mk_aged("u", "expired", Duration::hours(1));
    expired.ttl_seconds = Some(60);

    let mut forever = mk_aged("u", "forever", Duration::hours(1));
    forever.ttl_seconds = None;

    storage.save(expired).await.unwrap();
    storage.save(forever).await.unwrap();

    let cfg = SweepConfig {
        // Disable decay so we isolate the TTL phase.
        decay_amount: 0.0,
        decay_after: Duration::days(365),
        enforce_ttl: true,
        gc_threshold: -1.0,
    };
    let stats = storage.sweep(&cfg).await.unwrap();
    assert_eq!(stats.expired, 1);

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].content, "forever");
}

pub async fn sweep_ttl_disabled_keeps_expired<S: Storage>(storage: S) {
    // With `enforce_ttl=false`, even an expired row must survive — the
    // TTL phase is opt-in.
    let mut expired = mk_aged("u", "expired", Duration::hours(1));
    expired.ttl_seconds = Some(60);
    storage.save(expired).await.unwrap();

    let cfg = SweepConfig {
        decay_amount: 0.0,
        decay_after: Duration::days(365),
        enforce_ttl: false,
        gc_threshold: -1.0,
    };
    let stats = storage.sweep(&cfg).await.unwrap();
    assert_eq!(stats.expired, 0);

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 1);
}

pub async fn sweep_collects_zero_importance<S: Storage>(storage: S) {
    // Phase 3 deletes rows at or below the threshold. A row with
    // importance=0.0 is collected when threshold=0.0; a row with 0.1 is
    // not.
    let mut dead = Memory::new("u", "dead");
    dead.importance = 0.0;
    let mut alive = Memory::new("u", "alive");
    alive.importance = 0.1;
    storage.save(dead).await.unwrap();
    storage.save(alive).await.unwrap();

    let cfg = SweepConfig {
        decay_amount: 0.0, // disable phase 1 to isolate phase 3
        decay_after: Duration::days(365),
        enforce_ttl: false,
        gc_threshold: 0.0,
    };
    let stats = storage.sweep(&cfg).await.unwrap();
    assert_eq!(stats.collected, 1);

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].content, "alive");
}

pub async fn sweep_decay_then_collect_in_one_call<S: Storage>(storage: S) {
    // The end-to-end GC promise: a single sweep can decay an importance
    // to zero AND collect it in the same call. If this fails, decay is
    // just a number nobody enforces.
    let mut stale = mk_aged("u", "doomed", Duration::days(30));
    stale.importance = 0.05;
    storage.save(stale).await.unwrap();

    let cfg = SweepConfig {
        decay_amount: 0.1,
        decay_after: Duration::days(7),
        enforce_ttl: true,
        gc_threshold: 0.0,
    };
    let stats = storage.sweep(&cfg).await.unwrap();
    assert_eq!(stats.decayed, 1);
    assert_eq!(stats.collected, 1);

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert!(results.is_empty(), "row should be GC'd in same sweep");
}
