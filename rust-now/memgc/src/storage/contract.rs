//! Shared behavioral contract for every `Storage` adapter.
//!
//! Each adapter's test module calls these functions with a fresh storage
//! instance. If two adapters disagree on any contract function, the
//! suite fails for the divergent backend — that's the whole point.
//!
//! Test isolation: every contract function takes ownership of a fresh
//! `S: Storage` instance, so state never leaks between tests.

use crate::memory::{Memory, MemoryStatus, Query, ScoreWeights};
use crate::storage::{Storage, SweepAction, SweepConfig};
use chrono::{Duration, TimeZone, Utc};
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

pub async fn find_by_hash_returns_none_when_missing<S: Storage>(storage: S) {
    let result = storage.find_by_hash("nobody", "ffffffff").await.unwrap();
    assert!(result.is_none());
}

pub async fn find_by_hash_returns_existing_row<S: Storage>(storage: S) {
    // Saving a Memory and looking it up by content hash should round-
    // trip without the caller knowing the row's id. This is the
    // primitive `extract()` calls before deciding whether to write.
    let m = Memory::new("u", "User prefers dark mode.");
    let hash = m.content_hash.clone();
    let id = m.id;
    storage.save(m).await.unwrap();

    let found = storage
        .find_by_hash("u", &hash)
        .await
        .unwrap()
        .expect("hash lookup should hit");
    assert_eq!(found.id, id);
    assert_eq!(found.content, "User prefers dark mode.");
}

pub async fn archive_excludes_row_from_default_query<S: Storage>(storage: S) {
    // M8a phase 3 — archive() flips a row's status to Archived.
    // Default query returns Active rows only, so the archived row
    // disappears from retrieval. The row itself stays in storage.
    let m = Memory::new("u", "to be archived");
    let id = m.id;
    let lineage_id = m.lineage_id;
    storage.save(m).await.unwrap();

    storage.archive(id).await.unwrap();

    // Default query: archived row is invisible.
    let active = storage.query(&Query::for_scope("u")).await.unwrap();
    assert!(
        active.is_empty(),
        "archived row must be hidden from default query"
    );

    // include_archived: archived row is visible again.
    let q = Query {
        include_archived: true,
        ..Query::for_scope("u")
    };
    let visible = storage.query(&q).await.unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].status, MemoryStatus::Archived);

    // history(): archived row appears in the chain.
    let chain = storage.history(lineage_id).await.unwrap();
    assert_eq!(chain.len(), 1);
    assert_eq!(chain[0].status, MemoryStatus::Archived);
}

pub async fn archive_missing_id_is_silent<S: Storage>(storage: S) {
    // Mirror SQL UPDATE-on-missing-row semantics: archiving an id that
    // doesn't exist is a no-op, not an error.
    let result = storage.archive(Uuid::now_v7()).await;
    assert!(result.is_ok());
}

pub async fn history_returns_empty_for_unknown_lineage<S: Storage>(storage: S) {
    let chain = storage.history(Uuid::now_v7()).await.unwrap();
    assert!(chain.is_empty());
}

pub async fn history_returns_full_chain_ordered_by_version<S: Storage>(storage: S) {
    // Three rows in the same lineage at versions 1, 2, 3 with the v3
    // row Active and v1/v2 Archived. history() returns all three in
    // ascending version order.
    let mut v1 = Memory::new("u", "first version");
    v1.status = MemoryStatus::Archived;
    let lineage = v1.lineage_id;

    let mut v2 = Memory::new("u", "second version");
    v2.lineage_id = lineage;
    v2.version = 2;
    v2.status = MemoryStatus::Archived;

    let mut v3 = Memory::new("u", "third version");
    v3.lineage_id = lineage;
    v3.version = 3;
    // v3 keeps default Active status.

    storage.save(v1).await.unwrap();
    storage.save(v2).await.unwrap();
    storage.save(v3).await.unwrap();

    let chain = storage.history(lineage).await.unwrap();
    assert_eq!(chain.len(), 3);
    assert_eq!(chain[0].version, 1);
    assert_eq!(chain[1].version, 2);
    assert_eq!(chain[2].version, 3);
    assert_eq!(chain[0].content, "first version");
    assert_eq!(chain[2].content, "third version");
    assert_eq!(chain[2].status, MemoryStatus::Active);
}

pub async fn sweep_skips_archived_rows<S: Storage>(storage: S) {
    // Archived rows are immortal until explicit delete() — sweep() must
    // not touch them, even if their score would otherwise put them at
    // collection threshold. This is the audit guarantee.
    let mut ancient_archived = mk_aged("u", "ancient archived", Duration::days(365));
    ancient_archived.importance = 0.0;
    ancient_archived.status = MemoryStatus::Archived;
    storage.save(ancient_archived).await.unwrap();

    let mut ancient_active = mk_aged("u", "ancient active", Duration::days(365));
    ancient_active.importance = 0.0;
    storage.save(ancient_active).await.unwrap();

    let stats = storage.sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(stats.scanned, 1, "sweep must only scan Active rows");
    assert_eq!(stats.collected, 1, "active row should be collected");

    // Archived row survives.
    let q = Query {
        include_archived: true,
        ..Query::for_scope("u")
    };
    let remaining = storage.query(&q).await.unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].content, "ancient archived");
}

pub async fn find_by_hash_skips_archived_rows<S: Storage>(storage: S) {
    // Dedup must not match against an archived row — the user has
    // moved past that version of the content. Storing the same text
    // again should produce a fresh active row.
    let mut archived = Memory::new("u", "shared content");
    archived.status = MemoryStatus::Archived;
    let archived_id = archived.id;
    storage.save(archived).await.unwrap();

    let hit = storage
        .find_by_hash("u", &Memory::compute_hash("shared content"))
        .await
        .unwrap();
    assert!(
        hit.is_none() || hit.as_ref().unwrap().id != archived_id,
        "dedup must not match an archived row"
    );
}

pub async fn find_by_hash_is_scope_isolated<S: Storage>(storage: S) {
    // Identical content in two scopes is two distinct rows; the hash
    // lookup must respect scope so retrieving in scope `bob` never
    // returns `alice`'s memory.
    let alice = Memory::new("alice", "shared content");
    let bob = Memory::new("bob", "shared content");
    assert_eq!(
        alice.content_hash, bob.content_hash,
        "identical content → identical hash (sanity)"
    );
    let alice_id = alice.id;
    let bob_id = bob.id;
    storage.save(alice).await.unwrap();
    storage.save(bob).await.unwrap();

    let from_alice = storage
        .find_by_hash("alice", &Memory::compute_hash("shared content"))
        .await
        .unwrap()
        .unwrap();
    let from_bob = storage
        .find_by_hash("bob", &Memory::compute_hash("shared content"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(from_alice.id, alice_id);
    assert_eq!(from_bob.id, bob_id);
    assert_ne!(from_alice.id, from_bob.id);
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
    assert_eq!(stats.scanned, 0);
    assert_eq!(stats.expired, 0);
    assert_eq!(stats.collected, 0);
}

pub async fn sweep_collects_low_scoring_stale_rows<S: Storage>(storage: S) {
    // A row that's old (decayed recency), unimportant (low relevance),
    // and never recalled (zero frequency / diversity / consolidation /
    // conceptual) scores well below the default threshold.
    let mut stale = mk_aged("u", "stale", Duration::days(120));
    stale.importance = 0.0; // kill the relevance contribution too
    storage.save(stale).await.unwrap();

    let stats = storage.sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(stats.scanned, 1);
    assert_eq!(
        stats.collected, 1,
        "stale + low-importance row must be collected"
    );
    assert_eq!(stats.expired, 0);

    let remaining = storage.query(&Query::for_scope("u")).await.unwrap();
    assert!(remaining.is_empty());
}

pub async fn sweep_keeps_recently_touched_rows<S: Storage>(storage: S) {
    // A recent touch dominates the recency component (≈ 1.0). Even a
    // row with ancient `created_at` and importance = 0 scores
    // 0.15·1.0 = 0.15 from recency alone — comfortably above the
    // default 0.05 threshold.
    let mut fresh = mk_aged("u", "fresh", Duration::days(120));
    fresh.importance = 0.0;
    let id = fresh.id;
    storage.save(fresh).await.unwrap();
    storage.touch(id, Utc::now()).await.unwrap();

    let stats = storage.sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(stats.collected, 0, "recently-touched row must survive");

    let remaining = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(remaining.len(), 1);
}

pub async fn sweep_recency_uses_half_life_decay<S: Storage>(storage: S) {
    // A row aged 2× the configured half-life has recency ≈ 0.25.
    // With every other component at 0 and only the recency-weight
    // contributing, it scores ≈ 0.0375. A `survival_threshold` of 0.05
    // collects it; 0.03 keeps it.
    let mut aged = mk_aged("u", "aged", Duration::days(28));
    aged.importance = 0.0;
    storage.save(aged.clone()).await.unwrap();

    let collect_cfg = SweepConfig {
        half_life: Duration::days(14),
        survival_threshold: 0.05,
        enforce_ttl: false,
        ..SweepConfig::default()
    };
    let stats = storage.sweep(&collect_cfg).await.unwrap();
    assert_eq!(stats.collected, 1, "score ~0.0375 < threshold 0.05");

    // Re-save and re-sweep with a lower threshold — should now survive.
    storage.save(aged).await.unwrap();
    let keep_cfg = SweepConfig {
        survival_threshold: 0.03,
        ..collect_cfg
    };
    let stats = storage.sweep(&keep_cfg).await.unwrap();
    assert_eq!(stats.collected, 0, "score ~0.0375 > threshold 0.03");
}

pub async fn sweep_expires_ttl_rows<S: Storage>(storage: S) {
    // A row created an hour ago with ttl=60s is TTL-deleted regardless
    // of score. A row with no TTL stays.
    let mut expired = mk_aged("u", "expired", Duration::hours(1));
    expired.ttl_seconds = Some(60);

    let mut forever = mk_aged("u", "forever", Duration::hours(1));
    forever.ttl_seconds = None;

    storage.save(expired).await.unwrap();
    storage.save(forever).await.unwrap();

    // Threshold = 0 disables score-based collection so we isolate TTL.
    let isolate_ttl = SweepConfig {
        survival_threshold: 0.0,
        enforce_ttl: true,
        ..SweepConfig::default()
    };
    let stats = storage.sweep(&isolate_ttl).await.unwrap();
    assert_eq!(stats.expired, 1);
    assert_eq!(stats.collected, 0);

    let remaining = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].content, "forever");
}

pub async fn sweep_ttl_disabled_keeps_expired<S: Storage>(storage: S) {
    // With `enforce_ttl = false`, even an expired row survives. Score
    // collection is also disabled (threshold = -1) so this is the pure
    // "do nothing" path.
    let mut expired = mk_aged("u", "expired", Duration::hours(1));
    expired.ttl_seconds = Some(60);
    storage.save(expired).await.unwrap();

    let do_nothing = SweepConfig {
        survival_threshold: -1.0,
        enforce_ttl: false,
        ..SweepConfig::default()
    };
    let stats = storage.sweep(&do_nothing).await.unwrap();
    assert_eq!(stats.expired, 0);
    assert_eq!(stats.collected, 0);

    let remaining = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(remaining.len(), 1);
}

pub async fn sweep_score_dominates_over_legacy_importance<S: Storage>(storage: S) {
    // M7b changes the GC contract: a row's survival is decided by its
    // *score*, not just `importance`. A "low-importance" row that has
    // been recalled many times across many days has a high frequency +
    // diversity + consolidation contribution and survives, even though
    // its importance alone would have been collected pre-M7b.
    use chrono::NaiveDate;
    let mut popular = Memory::new("u", "popular");
    popular.importance = 0.0; // would be collected by old gc_threshold=0
    popular.recall_count = 20;
    popular.query_hashes = (0..10).map(|i| format!("h{i}")).collect();
    popular.recall_days = (0..16)
        .map(|i| {
            NaiveDate::from_ymd_opt(2026, 1, 1)
                .unwrap()
                .checked_add_days(chrono::Days::new(i as u64))
                .unwrap()
        })
        .collect();
    storage.save(popular).await.unwrap();

    let stats = storage.sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(
        stats.collected, 0,
        "high-frequency row must survive low importance"
    );
    assert_eq!(stats.scanned, 1);

    let remaining = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(remaining.len(), 1);
}

pub async fn sweep_stats_report_scanned_count<S: Storage>(storage: S) {
    // `scanned` is the new SweepStats field — useful telemetry: lets
    // callers compute survival ratio without a follow-up COUNT query.
    storage.save(Memory::new("u", "a")).await.unwrap();
    storage.save(Memory::new("u", "b")).await.unwrap();
    storage.save(Memory::new("u", "c")).await.unwrap();

    // Default config keeps fresh memories (recency = 1.0 → score ≈ 0.30).
    let stats = storage.sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(stats.scanned, 3);
    assert_eq!(stats.collected, 0);
    assert_eq!(stats.expired, 0);
}

// ----------------------------------------------------------------------
// M8b-E — search_by_text contract tests. The trait's default impl runs
// in-process BM25, so these run identically against every adapter that
// doesn't override (InMemory + SQLite + Postgres in M8b-E).
// ----------------------------------------------------------------------

pub async fn search_by_text_finds_lexical_match<S: Storage>(storage: S) {
    storage
        .save(Memory::new("u", "User prefers dark mode"))
        .await
        .unwrap();
    storage
        .save(Memory::new("u", "User likes spicy food"))
        .await
        .unwrap();
    storage
        .save(Memory::new("u", "Birthday is March 12"))
        .await
        .unwrap();

    let results = storage.search_by_text("u", "dark mode", 10).await.unwrap();
    assert!(
        !results.is_empty(),
        "lexical search must return the matching row"
    );
    assert!(
        results.iter().any(|(m, _)| m.content.contains("dark mode")),
        "matching row must be in results"
    );
    // Every score is non-negative.
    for (_, score) in &results {
        assert!(*score >= 0.0, "BM25 scores are non-negative");
    }
}

pub async fn search_by_text_ranks_rare_term_above_common<S: Storage>(storage: S) {
    // Five-doc corpus: 4 mention "the", 1 mentions "azure". A query for
    // both terms ranks the unique-term doc above any "the"-only doc.
    storage
        .save(Memory::new("u", "the cat sat on the mat"))
        .await
        .unwrap();
    storage
        .save(Memory::new("u", "the dog ran fast"))
        .await
        .unwrap();
    storage
        .save(Memory::new("u", "the rain in spain"))
        .await
        .unwrap();
    storage
        .save(Memory::new("u", "the wind blew hard"))
        .await
        .unwrap();
    storage
        .save(Memory::new("u", "azure sky overhead"))
        .await
        .unwrap();

    let results = storage.search_by_text("u", "the azure", 10).await.unwrap();
    assert!(!results.is_empty());
    assert!(
        results[0].0.content.contains("azure"),
        "rare-term doc must rank first; got: {:?}",
        results[0].0.content
    );
}

pub async fn search_by_text_empty_query_returns_empty<S: Storage>(storage: S) {
    storage.save(Memory::new("u", "anything")).await.unwrap();
    let results = storage.search_by_text("u", "", 10).await.unwrap();
    assert!(
        results.is_empty(),
        "empty query has no terms; result must be empty"
    );
}

pub async fn search_by_text_respects_limit<S: Storage>(storage: S) {
    for i in 0..5 {
        storage
            .save(Memory::new("u", format!("blue item number {i}")))
            .await
            .unwrap();
    }
    let results = storage.search_by_text("u", "blue", 3).await.unwrap();
    assert!(
        results.len() <= 3,
        "limit must cap results: got {}",
        results.len()
    );
}

pub async fn search_by_text_is_scope_isolated<S: Storage>(storage: S) {
    storage
        .save(Memory::new("alice", "blue secret"))
        .await
        .unwrap();
    storage
        .save(Memory::new("bob", "blue secret"))
        .await
        .unwrap();

    let alice_results = storage.search_by_text("alice", "blue", 10).await.unwrap();
    assert_eq!(alice_results.len(), 1);
    assert_eq!(alice_results[0].0.scope, "alice");
}

pub async fn search_by_embedding_default_returns_empty<S: Storage>(storage: S) {
    // Adapters without a vector index inherit the default impl, which
    // returns Empty. This test pins that contract so InMemory + SQLite
    // can never silently start returning bogus vector results.
    storage.save(Memory::new("u", "anything")).await.unwrap();
    let results = storage
        .search_by_embedding("u", &[0.1_f32; 4], 10)
        .await
        .unwrap();
    assert!(
        results.is_empty(),
        "default search_by_embedding must return empty"
    );
}

pub async fn sweep_zero_weights_collects_everything<S: Storage>(storage: S) {
    // Edge case: zero out every weight → every row scores 0 → every
    // row falls below any positive threshold and gets collected. This
    // is the "evict everything" escape hatch and proves the
    // weight-driven contract is honored.
    storage.save(Memory::new("u", "a")).await.unwrap();
    storage.save(Memory::new("u", "b")).await.unwrap();

    let cfg = SweepConfig {
        weights: ScoreWeights {
            frequency: 0.0,
            relevance: 0.0,
            diversity: 0.0,
            recency: 0.0,
            consolidation: 0.0,
            conceptual: 0.0,
        },
        survival_threshold: 0.001, // any positive threshold
        ..SweepConfig::default()
    };
    let stats = storage.sweep(&cfg).await.unwrap();
    assert_eq!(stats.scanned, 2);
    assert_eq!(stats.collected, 2);

    let remaining = storage.query(&Query::for_scope("u")).await.unwrap();
    assert!(remaining.is_empty());
}

// ----------------------------------------------------------------------
// UI-A — dry_sweep contract tests. The reference contract: dry_sweep
// returns one row per active memory with the same classification an
// actual sweep() would apply. Adapters that override must agree with
// this reference, byte-for-byte.
// ----------------------------------------------------------------------

pub async fn dry_sweep_classifies_keep_active<S: Storage>(storage: S) {
    // A fresh row scores ~0.30 under default weights — well above the
    // 0.05 threshold. dry_sweep should mark it KeepActive.
    storage.save(Memory::new("u", "fresh row")).await.unwrap();
    let preview = storage.dry_sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].action, SweepAction::KeepActive);
    assert_eq!(preview[0].memory.content, "fresh row");
    assert!(preview[0].score > SweepConfig::default().survival_threshold);
}

pub async fn dry_sweep_classifies_collect<S: Storage>(storage: S) {
    // An ancient unimportant row scores below 0.05; dry_sweep marks
    // it Collect.
    let mut stale = mk_aged("u", "stale", Duration::days(120));
    stale.importance = 0.0;
    storage.save(stale).await.unwrap();
    let preview = storage.dry_sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].action, SweepAction::Collect);
}

pub async fn dry_sweep_classifies_expire<S: Storage>(storage: S) {
    // A TTL-elapsed row is Expire regardless of score.
    let mut expired = mk_aged("u", "expired", Duration::hours(1));
    expired.ttl_seconds = Some(60);
    storage.save(expired).await.unwrap();
    let preview = storage.dry_sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].action, SweepAction::Expire);
}

pub async fn dry_sweep_skips_archived_rows<S: Storage>(storage: S) {
    // Archived rows must not appear in dry_sweep — the audit
    // guarantee mirrors what sweep() honors.
    let mut active = Memory::new("u", "active");
    active.status = MemoryStatus::Active;
    let mut archived = Memory::new("u", "archived");
    archived.status = MemoryStatus::Archived;
    storage.save(active).await.unwrap();
    storage.save(archived).await.unwrap();
    let preview = storage.dry_sweep(&SweepConfig::default()).await.unwrap();
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].memory.content, "active");
}

// ----------------------------------------------------------------------
// Phase 3 — `session_date` round-trip + date-range filter contract.
// Every adapter must (1) preserve `session_date` across save/query and
// (2) honor `Query::session_date_after` / `..before` half-open bounds.
// ----------------------------------------------------------------------

pub async fn session_date_round_trips<S: Storage>(storage: S) {
    // Save a row with a known session_date, query without filters,
    // confirm the field came back identical (modulo ms truncation
    // that some backends apply — we use a clean second-aligned
    // timestamp to dodge that).
    let event = Utc.with_ymd_and_hms(2023, 1, 19, 10, 30, 0).unwrap();
    let mut m = Memory::new("u", "Jon lost his job on January 19, 2023.");
    m.session_date = Some(event);
    let id = m.id;
    storage.save(m).await.unwrap();

    let rows = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].session_date, Some(event));
}

pub async fn session_date_defaults_to_none_for_new_rows<S: Storage>(storage: S) {
    // A row constructed without setting session_date stays None on
    // round-trip — Phase 3 is strictly additive, not a stealth default.
    storage
        .save(Memory::new("u", "no timestamp"))
        .await
        .unwrap();
    let rows = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].session_date.is_none());
}

pub async fn session_date_range_filter_brackets_rows<S: Storage>(storage: S) {
    // Three rows in three months. Query for January only with the
    // canonical half-open bracket [2023-01-01, 2023-02-01) — only the
    // January row should come back.
    for (month, day) in [(1, 19), (2, 14), (3, 5)] {
        let mut m = Memory::new("u", format!("event in month {month}"));
        m.session_date = Some(Utc.with_ymd_and_hms(2023, month, day, 12, 0, 0).unwrap());
        storage.save(m).await.unwrap();
    }

    let january_only = Query {
        session_date_after: Some(Utc.with_ymd_and_hms(2023, 1, 1, 0, 0, 0).unwrap()),
        session_date_before: Some(Utc.with_ymd_and_hms(2023, 2, 1, 0, 0, 0).unwrap()),
        ..Query::for_scope("u")
    };
    let results = storage.query(&january_only).await.unwrap();
    assert_eq!(results.len(), 1, "exactly one row should fall in January");
    assert!(results[0].content.contains("month 1"));
}

pub async fn session_date_range_filter_excludes_unstamped_rows<S: Storage>(storage: S) {
    // One stamped row inside the range, one stamped row outside, one
    // unstamped row. With a bound active, only the stamped-inside row
    // qualifies — the unstamped row can't satisfy "events in this
    // window" so it is excluded by design.
    let mut inside = Memory::new("u", "stamped inside");
    inside.session_date = Some(Utc.with_ymd_and_hms(2023, 6, 15, 0, 0, 0).unwrap());
    let mut outside = Memory::new("u", "stamped outside");
    outside.session_date = Some(Utc.with_ymd_and_hms(2024, 6, 15, 0, 0, 0).unwrap());
    let unstamped = Memory::new("u", "unstamped");
    storage.save(inside).await.unwrap();
    storage.save(outside).await.unwrap();
    storage.save(unstamped).await.unwrap();

    let q = Query {
        session_date_after: Some(Utc.with_ymd_and_hms(2023, 1, 1, 0, 0, 0).unwrap()),
        session_date_before: Some(Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap()),
        ..Query::for_scope("u")
    };
    let results = storage.query(&q).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].content, "stamped inside");
}

pub async fn session_date_range_filter_inclusive_lower_exclusive_upper<S: Storage>(storage: S) {
    // Half-open semantics: a row exactly at `after` is included, a
    // row exactly at `before` is excluded. Locking this contract here
    // means month-bucket queries compose without overlap or gaps.
    let lower = Utc.with_ymd_and_hms(2023, 6, 1, 0, 0, 0).unwrap();
    let upper = Utc.with_ymd_and_hms(2023, 7, 1, 0, 0, 0).unwrap();

    let mut at_lower = Memory::new("u", "at lower");
    at_lower.session_date = Some(lower);
    let mut at_upper = Memory::new("u", "at upper");
    at_upper.session_date = Some(upper);
    storage.save(at_lower).await.unwrap();
    storage.save(at_upper).await.unwrap();

    let q = Query {
        session_date_after: Some(lower),
        session_date_before: Some(upper),
        ..Query::for_scope("u")
    };
    let results = storage.query(&q).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].content, "at lower");
}

pub async fn session_date_filter_unbounded_returns_all<S: Storage>(storage: S) {
    // No bounds set — both stamped and unstamped rows come back, the
    // pre-Phase-3 behavior is preserved.
    let mut stamped = Memory::new("u", "stamped");
    stamped.session_date = Some(Utc.with_ymd_and_hms(2023, 1, 1, 0, 0, 0).unwrap());
    let unstamped = Memory::new("u", "unstamped");
    storage.save(stamped).await.unwrap();
    storage.save(unstamped).await.unwrap();

    let results = storage.query(&Query::for_scope("u")).await.unwrap();
    assert_eq!(results.len(), 2);
}

pub async fn dry_sweep_matches_sweep_classification<S: Storage>(storage: S) {
    // The headline contract: the set of memories dry_sweep would
    // delete equals the set sweep actually deletes. Build a corpus
    // mixing all three actions, run dry_sweep, capture which ids
    // would be deleted, then run sweep and compare row counts.
    storage.save(Memory::new("u", "fresh")).await.unwrap();

    let mut stale = mk_aged("u", "stale", Duration::days(120));
    stale.importance = 0.0;
    storage.save(stale).await.unwrap();

    let mut expired = mk_aged("u", "expired", Duration::hours(1));
    expired.ttl_seconds = Some(60);
    storage.save(expired).await.unwrap();

    let cfg = SweepConfig::default();
    let preview = storage.dry_sweep(&cfg).await.unwrap();
    let predicted_deleted: usize = preview
        .iter()
        .filter(|r| r.action != SweepAction::KeepActive)
        .count();

    let stats = storage.sweep(&cfg).await.unwrap();
    let actual_deleted = stats.expired + stats.collected;
    assert_eq!(
        predicted_deleted as u64, actual_deleted,
        "dry_sweep must predict exactly what sweep deletes"
    );
}
