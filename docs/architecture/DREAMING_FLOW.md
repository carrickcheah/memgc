# `dreaming()` flow

How `mc.dreaming()` runs the three-phase agentic pipeline, step by step.
This is the companion to [`ANSWER_FLOW.md`](ANSWER_FLOW.md): `answer()`
reads memory, `dreaming()` curates it.

> **Doc status:** reflects shipped v1.0.0a1 (commit `c6f741b`).
> Full design rationale lives in [`docs/superpowers/specs/2026-05-16-agentic-dreaming-design.md`](../superpowers/specs/2026-05-16-agentic-dreaming-design.md).
> Borrowing analysis: [`DREAMING_CLAUDE_STUDY.md`](DREAMING_CLAUDE_STUDY.md) + [`DREAMING_OPENCLAW_STUDY.md`](DREAMING_OPENCLAW_STUDY.md).

---

## Index

- [Calling `mc.dreaming()`](#calling-mcdreaming) — signature + return value
- [LIGHT phase ( LLM = 0 )](#light-phase--llm--0-) — copy, load, score
  - [Phase 0. Copy source → output DB](#phase-0-copy-source--output-db)
  - [Phase 1. Load memories + linked sessions](#phase-1-load-memories--linked-sessions)
  - [Phase 2. Score 6 components + pre-filter](#phase-2-score-6-components--pre-filter)
- [REM phase ( LLM = S + 0 )](#rem-phase--llm--s--0-) — cluster, insight-mine
  - [Phase 3. Cluster border + cold candidates](#phase-3-cluster-border--cold-candidates)
  - [Phase 5. Insight mining from sessions](#phase-5-insight-mining-from-sessions)
- [DEEP phase ( LLM = K )](#deep-phase--llm--k-) — judge, commit
  - [Phase 4. LLM Judge per cluster](#phase-4-llm-judge-per-cluster)
  - [Phase 6. Commit transactionally + Dream Diary](#phase-6-commit-transactionally--dream-diary)
- [The `Dream` return value](#the-dream-return-value)
- [Observability — events, diary, dream_log](#observability--events-diary-dream_log)
- [Cost model](#cost-model)
- [Working with `mc.explain()` and `mc.health()`](#working-with-mcexplain-and-mchealth)
- [What v1.0 changed vs the v0.4.0 it replaced](#what-v10-changed-vs-the-v040-it-replaced)

**Total LLM calls per dream: K + S** (K = cluster count, typ. 5-50; S = session count, typ. 0-20). Wall time ~5-15s.
**Total SQL statements: ~10** spread across Phases 0/1/6.
**Side effect on input DB: ZERO** — the input is bit-for-bit unchanged after the call.

---

## Calling `mc.dreaming()`

```python
dream = mc.dreaming(
    into="memory.dreamed.db",                  # REQUIRED — output path; must not exist
    instructions="Focus on dates and decisions.",  # operator's domain lens (≤4096 chars)
    sessions=["sess_a", "sess_b"],             # optional extra sessions to mine
    gates=PromotionGates(min_score=0.10, min_recall_count=1, min_unique_queries=1),
    timeout_s=600.0,
    diary_path="memory.dreamed.diary.md",       # default: into + ".diary.md"
    verbose=True,                               # streams [dream] events to stderr
    on_event=callback,                          # optional DreamEvent callback
    _experimental_weights=None,                 # power-user score weight override
)
# Original mc.storage at "memory.db" is untouched.
# The dreamed result is at dream.output_path.
```

The output DB is a fully functional memgc store you can attach via `MemGC.open(dream.output_path)`. Promote by adopting it as your live DB; discard by deleting the file.

---

## LIGHT phase ( LLM = 0 )

Cheap, deterministic, no LLM. Prepares the candidate set Phase 4 will judge.

### Phase 0. Copy source → output DB

```sql
-- SQLite online backup API: atomic, faster than file copy
sqlite3.Connection.backup(dst_conn)
```

`Storage.clone_to_path(into)` materializes a byte-for-byte copy of the source DB at `into`. Raises `FileExistsError` → `Dream(status="failed", error.type=OUTPUT_PATH_BLOCKED)` if `into` already exists.

**From here on, every read AND write hits the OUTPUT DB.** The source connection is closed. This is the structural fix for Gap E (no restore path) — if the dream goes wrong, just delete the output file.

**Cost:** ~50-100ms on a 10K-row DB.

### Phase 1. Load memories + linked sessions

```python
memories       = out_storage.list_active_extracted()   # kind IN ('extracted','summary')
entity_counts  = out_storage.entity_counts_for([m.id for m in memories])
recall_signals = out_storage.recall_signals_for([m.id for m in memories])
linked_session_ids = out_storage.list_sessions_linked_to_memories([m.id for m in memories])

# Pre-load session messages on the MAIN THREAD (Phase 5 workers read this dict)
pre_loaded_messages = {
    sid: out_storage.load_messages_for_session(sid)
    for sid in linked_session_ids
}
```

`recall_signals_for` returns `RecallSignals(avg_cosine, distinct_queries, total_hits)` per memory — sourced from `memory_recall_log` rows that `mc._recall()` writes on every hit.

**Why pre-load sessions here:** Phase 5 runs LLM calls in a `ThreadPoolExecutor`. SQLite's default `check_same_thread=True` rejects cross-thread connection access, so we materialize session messages into a Python dict before spawning workers (closes Critical bug C1 from the v1.0 review).

**Cost:** 3-5 SQL queries; ~50-150ms.

### Phase 2. Score 6 components + pre-filter

```python
for memory in memories:
    components = score_components(
        memory, now, half_life_days=90.0,
        entity_count=entity_counts[memory.id],
        signals=recall_signals[memory.id],
    )
    score = weighted_score(memory, ...)  # weighted sum, ∈ [0, 1]

    if score >= 0.30:        memory → HOT     (skip phases 3-5, candidate for promote)
    elif score < 0.10:       memory → COLD    (candidate for archive judgement)
    else:                    memory → BORDER  (candidate for judgement)
```

**The 6 components (each ∈ [0, 1]):**

| # | Component | Formula | Weight | Source |
|---|---|---|---|---|
| 1 | frequency | `log1p(recall_count) / log1p(10)` | 0.24 | `memory.recall_count` |
| 2 | relevance | `AVG(cosine)` from `memory_recall_log` | 0.28 | per-recall cosine |
| 3 | recency | `exp(-ln(2) · age / 90)` | 0.15 | `last_recalled_at` or `created_at` |
| 4 | diversity | `min(distinct_query_hash / 5, 1.0)` | 0.14 | `memory_recall_log.query_hash` |
| 5 | consolidation | `min((version - 1) / 5, 1.0)` | 0.12 | `memory.version` (bumped on dedup) |
| 6 | conceptual | `min((entity_count - 1) / 5, 1.0)` | 0.07 | non-speaker entities |
| | **sum** | | **1.00** | enforced by `ScoreWeights.__post_init__` |

**The speaker-exclusion trick (Gap A fix):** conceptual subtracts 1 from `entity_count` because `extract()` always tags the speaker as a person-entity. A speaker-only memory now scores **0** on conceptual — under v0.4.0 it scored 0.167 (the per-row floor that made default archives = 0).

**Worked: 250d-old, never-recalled, single-entity row:**

```
freq          = 0
relevance     = 0
recency       = exp(-ln 2 · 250 / 90) = 0.146
diversity     = 0
consolidation = 0
conceptual    = 0          ← was 0.167 under v0.4.0 (Gap A)
score         = 0.15 · 0.146 = 0.022
```

**0.022 < 0.10 → COLD.** All three promotion gates fail → memory archives. Gap A closed.

**Cost:** pure Python, O(N) over active rows. ~50ms / 10K rows.

---

## REM phase ( LLM = S + 0 )

LLM-driven reflection. **No promotion happens here** — REM produces candidates only, Deep decides.

### Phase 3. Cluster border + cold candidates

```python
candidate_memories = border + cold

# Build entity_links from memory_entity table
entity_links = {
    m.id: {row[0] for row in out_storage.conn.execute(
        "SELECT entity_id FROM memory_entity WHERE memory_id = ?", (m.id,)
    )}
    for m in candidate_memories
}

clusters = cluster_candidates(
    candidate_memories,
    entity_links,
    cos_threshold=0.85,
    min_shared_entities=2,
)
```

**Two joining axes** (memories joined into a cluster if EITHER fires):

| Axis | Rule | Cost |
|---|---|---|
| **A. Entity overlap** | Two memories share ≥ 2 entities | SQL set intersection (cheap) |
| **B. Embedding cosine** | Cosine ≥ 0.85 on the bge-m3 embeddings | numpy pairwise dot |

Union-find on the resulting edge set produces **K disjoint clusters**. Singletons (no joins) become size-1 clusters.

**Why this matters:** the Judge in Phase 4 sees CLUSTERS, not single rows. That's what enables MERGE decisions — the LLM can only spot near-duplicates when it sees them side by side.

**Cost:** 0 LLM, ~200-500ms on typical candidate sets.

### Phase 5. Insight mining from sessions

```python
def _mine_one(sid: str):
    messages = pre_loaded_messages[sid]  # main-thread pre-load (C1 fix)
    existing = [m for m in memories if sid in memories_of_session]
    return mine_insights_from_session(messages, existing, instructions, mc.llm)

with ThreadPoolExecutor(max_workers=8) as ex:
    for sid, facts in ex.map(_mine_one, linked_session_ids + extra_sessions):
        insight_facts.append((sid, facts))
```

**One LLM call per session** (parallel, max 8 in flight). Prompt: `prompts/insight.md`. Returns 0-5 new atomic facts the original `extract()` may have missed, grounded in literal transcript quotes.

**Anti-hallucination guardrail (Borrow #4 from OpenClaw):** insight facts are stored as `kind='insight'`, **not recallable** until a future dream's Deep phase scores and promotes them. They live in the output DB but `_recall()` filters them out.

**Cost:** S LLM calls in parallel (S = unique session count). Wall time ≈ single-call latency (~3-8s).

---

## DEEP phase ( LLM = K )

This is the only phase that mutates the output DB beyond the Phase-0 copy.

### Phase 4. LLM Judge per cluster

```python
def _judge_one(cluster):
    members = [m for m in candidates if m.id in cluster.memory_ids]
    return judge_cluster(
        cluster_memories=members,
        linked_quotes=linked_quotes_cache.get(cluster.cluster_id, []),
        instructions=instructions,
        llm=mc.llm,
    )

with ThreadPoolExecutor(max_workers=8) as ex:
    judge_outcomes = list(ex.map(_judge_one, clusters))
```

**One LLM call per cluster** (parallel, max 8 in flight). Prompt: `prompts/judge.md`. Output is **strict JSON** with one of 4 decisions:

| Decision | Meaning | Output fields used |
|---|---|---|
| **KEEP** | Every memory is independently worth retaining | none |
| **ARCHIVE** | The whole cluster is stale or redundant | (implicit: all cluster IDs archive) |
| **MERGE** | 2+ memories say the same thing → produce 1 canonical | `canonical_memory` (the text) |
| **PRUNE** | Some stale, some not | `survive_ids` + `archive_ids` (must partition the cluster) |

**Fail-safe:** malformed JSON or validation failure → retry once with stricter instruction. Still malformed → outcome = `KEEP` with reason `"judge: malformed response after retry"`. **No data loss on LLM failure.**

**Three structural guards:**

1. **Multi-gate verification** — even if the Judge says ARCHIVE on a memory, the orchestrator still checks `PromotionGates.archives(score, recall_count, distinct_queries)`. ALL three gates must fail for the archive to commit.
2. **JSON-validated partition** — PRUNE must cover the cluster exactly (`survive_ids ∪ archive_ids == cluster_ids`).
3. **Canonical text grounding** — MERGE's `canonical_memory` is rendered into the cluster prompt, so the LLM has the source text to draw from.

**Cost:** K LLM calls in parallel. Wall time ≈ single-call latency (~3-8s).

### Phase 6. Commit transactionally + Dream Diary

One pass over the judge outcomes assembles the write set, then it all commits to the output DB:

```python
canonical_per_cluster: dict[int, str] = {}  # cluster_id → canonical Memory.id

for cluster, outcome in judge_outcomes:
    if outcome.decision == MERGE and outcome.canonical_memory:
        canon = Memory(text=outcome.canonical_memory, embedding=[0.0]*1024, kind="summary")
        out_storage.insert(canon)
        canonical_per_cluster[cluster.cluster_id] = canon.id  # UUID, not the text (C5 fix)
        archive_ids.extend(outcome.archive_ids)
    elif outcome.decision in (ARCHIVE, PRUNE):
        for mid in outcome.archive_ids:
            sig = recall_signals[mid]
            if gates.archives(scores[mid], mem_lookup[mid].recall_count, sig.distinct_queries):
                archive_ids.append(mid)
    # KEEP: no-op

# Insert insights from Phase 5 (kind='insight', status='active', not recallable)
for sid, fact in insight_facts:
    out_storage.insert(Memory(text=fact.text, embedding=mc.embedder.embed_one(fact.text),
                              speaker=fact.speaker, kind="insight"))

# Apply the commits
out_storage.archive_many(archive_ids)
out_storage.delete_orphan_entity_links(archive_ids)   # Gap G fix
out_storage.promote_many(hot_ids_not_yet_promoted)     # short-term → long-term

# Audit log (introspectable via mc.explain)
out_storage.append_dream_log(dream_id=..., scanned=..., archived=..., ...)
for cluster, outcome in judge_outcomes:
    out_storage.append_dream_decision(
        dream_id, cluster.cluster_id, outcome.decision, outcome.reason,
        outcome.archive_ids, canonical_per_cluster.get(cluster.cluster_id),  # UUID
    )

# Narrative artifact
write_diary(diary_path, dream_id, source_db_path, into, instructions, stats, ...)
```

**The orphan cleanup (Gap G fix):** archived memories' rows in `memory_entity` are deleted in the same transaction. The entity graph stays sized to live data.

**The promote-to-long-term move:** memories that crossed the HOT threshold (score ≥ 0.30) AND don't already have `promoted_at` get stamped. The `promoted_at` column is what distinguishes short-term provisional rows from durable long-term ones.

**Cost:** ~4 SQL statements (`UPDATE … WHERE id IN (…)` × 3 + INSERT into audit tables). Single COMMIT. ~50-200ms.

---

## The `Dream` return value

```python
@dataclass(frozen=True)
class Dream:
    status: Literal["completed", "failed", "canceled"]
    output_path: Path | None     # the dreamed DB
    diary_path: Path | None      # the narrative diary
    instructions: str | None     # echo back
    stats: DreamStats            # quantitative summary
    error: DreamError | None     # populated on status='failed'
    started_at: str
    ended_at: str
```

`DreamStats` carries:
- `scanned / archived / merged / promoted / kept / insights_pending`
- `elapsed_s` + `elapsed_per_phase` dict
- `llm_calls / llm_tokens_in / llm_tokens_out`
- `decisions: {"KEEP": N, "ARCHIVE": N, "MERGE": N, "PRUNE": N}`
- `archived_ids / merged_ids / insight_ids` lists

`DreamError.type` is a `StrEnum`: `TIMEOUT / INTERNAL_ERROR / STORE_TOO_LARGE / SESSION_UNAVAILABLE / LLM_FAILED / OUTPUT_PATH_BLOCKED / INPUT_PATH_UNAVAILABLE`.

---

## Observability — events, diary, dream_log

Three layers of visibility into what a dream did:

### 1. Stream events live (CLAUDE.md "watch the bench think" rule)

```sh
uv run python examples/locomo_conv1.py --skip-ingest --dreaming-bench 2>&1 | tee dream.log
```

With `verbose=True`, the orchestrator writes per-phase events to stderr:

```
[dream] light.0 (0.04s): copied source → memory.dreamed.db
[dream] light.1 (0.13s): loaded N memories, K linked sessions
[dream] light.2 (0.05s): scored: HOT=783 BORDER=189 COLD=30
[dream] rem.3   (0.21s): clustered 219 into 14 groups
[dream] rem.5   (4.8s):  mined 3 insights from 12 sessions
[dream] deep.4  (5.2s):  judged 14 clusters
[dream] deep.6  (0.18s): committed: archived=44 promoted=20 merged=2
```

### 2. Markdown Dream Diary alongside the output DB

`memory.dreamed.diary.md`:

```yaml
---
dream_id: drm_abc123
source_db: /path/memory.db
output_db: /path/memory.dreamed.db
scanned: 1002
archived: 44
merged: 2
promoted: 20
insights_pending: 3
elapsed_s: 9.245
---

# Dream Diary — 2026-05-18T03:00:00Z
...
## Cluster decisions
- Cluster 0 — MERGE: 4 memories about Bob's color preference; canonical produced
- Cluster 7 — ARCHIVE: stale 270d+ ago, no recalls
...
```

### 3. Persisted audit tables (introspectable via mc.explain)

- `dream_log` — one row per dream call: status, paths, counts, timing
- `dream_decision` — one row per cluster: decision, reason, archived_ids (JSON), canonical_id (UUID)

`mc.explain(memory_id)` joins through these to show **"last dream decision: ARCHIVE — reason: stale 270d+ ago"** on any memory the dream touched.

---

## Cost model

| Phase | LLM calls | SQL | Wall time |
|---|---|---|---|
| 0. Copy | 0 | 1 (BACKUP) | 50-100ms |
| 1. Load | 0 | 3-5 | 50-150ms |
| 2. Score | 0 | 0 (pure Python) | ~50ms / 10K rows |
| 3. Cluster | 0 | 1 (entity_links) | 200-500ms |
| 4. Judge | **K parallel** | 0 | ~3-8s wall |
| 5. Insight | **S parallel** | 0 | ~3-8s wall |
| 6. Commit | 0 | ~4 | 50-200ms |
| **Total** | **K + S** | **~10** | **~5-15s** |

K = cluster count (typ. 5-50). S = unique session count (typ. 0-20).

**Compare to v0.4.0:** ~50ms, zero LLM calls — but archived **0 rows** at default thresholds on real data (Gap A). v1.0 trades latency for correctness; dreaming runs infrequently (weekly/monthly cron, not per-request) so the wall-time hit lives in operator time, not user-perceived latency.

---

## Working with `mc.explain()` and `mc.health()`

Two introspection helpers (allowed beyond the 5 primitives — they're scaffolding, not category variants).

### `mc.explain(selector)` — per-memory score breakdown

```python
exp = mc.explain("ancient cold fact")  # substring match
print(exp.score_components)
# {'frequency': 0.0, 'relevance': 0.0, 'recency': 0.146,
#  'diversity': 0.0, 'consolidation': 0.0, 'conceptual': 0.0}
print(exp.weighted_score)            # 0.022
print(exp.would_archive)             # True
print(exp.gates)
# {'min_score': GateResult(name='min_score', threshold=0.10, actual=0.022, passes=False),
#  'min_recall_count': GateResult(name='min_recall_count', threshold=1, actual=0, passes=False),
#  'min_unique_queries': GateResult(name='min_unique_queries', threshold=1, actual=0, passes=False)}
print(exp.last_dream_decision)       # "ARCHIVE" — if any dream ran on this memory
```

**Selector matching, in order:**
1. UUID exact match
2. Text substring (returns first; `.ambiguous=True` if multiple)
3. Entity name (case-insensitive)

### `mc.health(deep=, fix=)` — DB health probe

```python
report = mc.health()                                    # cheap counts only
report = mc.health(deep=True)                           # + embedding roundtrip + index probe
report = mc.health(deep=True, fix=True)                 # + normalize legacy tz timestamps
print(report.active_count, report.archived_count,
      report.promoted_count, report.pending_insight_count,
      report.last_dream_at, report.embedding_roundtrip_ms)
```

---

## What v1.0 changed vs the v0.4.0 it replaced

The v0.4.0 architecture was a pure-Python 4-component scorer with `dry_run`. It had **seven structural gaps** (documented in detail in the [Claude](DREAMING_CLAUDE_STUDY.md) + [OpenClaw](DREAMING_OPENCLAW_STUDY.md) studies). v1.0 closure status:

| Gap | v0.4.0 symptom | v1.0 closure |
|---|---|---|
| A | Default threshold archived **0 rows** on real data — speaker-entity floor | Conceptual excludes speaker. Multi-gate replaces single threshold. **Closed.** |
| B | Consolidation component (20% of score) was silently 0 | `extract()` bumps `version` on dedup-merge. **Closed.** |
| C | No semantic signal — contradictions and near-duplicates both survived | LLM Judge per cluster (KEEP/ARCHIVE/MERGE/PRUNE). **Closed.** |
| D | No coverage preservation — topics could be wiped entirely | Coverage budget deferred to v1.1 (no half-implementation in v1.0). |
| E | Archive was one-way; no restore path | Read-only input + new output DB. **Closed.** |
| F | No importance-at-write — every fact births at weight 1.0 | Deferred to v1.1 (Phase 4 `instructions` absorbs most of the value). |
| G | Orphan `memory_entity` / `entity_edge` rows leaked forever | `delete_orphan_entity_links` in Phase 6 commit. **Closed.** |

**5 of 7 gaps closed in v1.0.** D and F are explicitly deferred to v1.1 — neither half-implemented.

**Other v1.0 deltas:**
- `Memory.kind` lane separation (`extracted` / `summary` / `insight` / `narrative`) — anti-hallucination by construction
- `Memory.promoted_at` distinguishes short-term provisional from long-term durable memories
- New schema tables: `session`, `session_message`, `memory_provenance`, `memory_recall_log`, `dream_log`, `dream_decision`
- `extract()` now persists session transcripts + links provenance → enables REM phase mining
- `_recall()` logs every hit to `memory_recall_log` → feeds relevance + diversity score components

---

## Status

- **Code:** shipped on `main` at `c6f741b` (v1.0.0a1, 2026-05-16).
- **Tests:** 170/170 passing including session-linked C1 regression. Ruff + mypy clean.
- **Bench gate:** pending operator-triggered run. Instructions in [`docs/logs/dreaming-v1-bench-instructions.md`](../logs/dreaming-v1-bench-instructions.md). Four gates: overall score delta ≥ −2pt, archives ≥ 30/1000, latency ≤ +20%, no category drops > 5pt.
- **Known follow-ups (Important, not blockers):** I1 token overcounting in insight aggregation, I2 gate semantic consistency between `explain()` and orchestrator (**closed** — `explain()` feeds `RecallSignals.total_hits` to the gate, matching the orchestrator), I3 MERGE bypasses gates, I4 canonical merged row has placeholder embedding (BM25-only recall), I5 mining runs every dream, I8 `PRAGMA foreign_keys = ON` not set. Tracked for v1.0a2.

---

## References

- [`ANSWER_FLOW.md`](ANSWER_FLOW.md) — companion architecture doc for `answer()`
- [`docs/superpowers/specs/2026-05-16-agentic-dreaming-design.md`](../superpowers/specs/2026-05-16-agentic-dreaming-design.md) — authoritative spec
- [`docs/superpowers/plans/2026-05-16-agentic-dreaming-plan.md`](../superpowers/plans/2026-05-16-agentic-dreaming-plan.md) — 18-task TDD implementation plan
- [`DREAMING_CLAUDE_STUDY.md`](DREAMING_CLAUDE_STUDY.md) — Claude Managed-Agents Dreams borrowing analysis
- [`DREAMING_OPENCLAW_STUDY.md`](DREAMING_OPENCLAW_STUDY.md) — OpenClaw memory-core borrowing analysis + locked architecture
- [`docs/logs/dreaming-v1-bench-instructions.md`](../logs/dreaming-v1-bench-instructions.md) — full LoCoMo bench gate procedure
- `memgc-py/src/memgc/dream/orchestrator.py` — pipeline entry point
- `memgc-py/src/memgc/dream/score.py` — 6-component score
- `memgc-py/src/memgc/dream/cluster.py` — Phase 3 union-find
- `memgc-py/src/memgc/dream/judge.py` — Phase 4 LLM Judge
- `memgc-py/src/memgc/dream/insight.py` — Phase 5 mining
- `memgc-py/src/memgc/dream/diary.py` — narrative artifact
