# dreaming() — OpenClaw Dreaming study

How OpenClaw's `memory-core` Dreaming feature works, what's portable to
memgc, and how its design overlaps + diverges from the
[Claude Dreams study](DREAMING_CLAUDE_STUDY.md).

Source: [docs.openclaw.ai/concepts/dreaming](https://docs.openclaw.ai/concepts/dreaming),
plus the Memory configuration reference and the Memory CLI doc.

This is the third architecture in the brainstorm:

1. [memgc dreaming() today (v0.4.0)](DREAMING_FLOW.md) — pure-Python 4-component scorer
2. [Claude Dreams](DREAMING_CLAUDE_STUDY.md) — single LLM-driven async job, read-only input + new output store
3. **OpenClaw Dreaming** — three biological-sleep-inspired phases with cron scheduling, file-based state, and a "Dream Diary" narrative artifact (this doc)

---

## Index

- [1. What OpenClaw Dreaming does, in one paragraph](#1-what-openclaw-dreaming-does-in-one-paragraph)
- [2. The 3-phase model (Light / Deep / REM)](#2-the-3-phase-model-light--deep--rem)
- [3. Deep ranking — the 6 weighted signals](#3-deep-ranking--the-6-weighted-signals)
- [4. Side-by-side: Claude Dreams ↔ OpenClaw Dreaming ↔ memgc](#4-side-by-side-claude-dreams--openclaw-dreaming--memgc)
- [5. The 7 patterns worth borrowing (ranked)](#5-the-7-patterns-worth-borrowing-ranked)
- [6. The 4 patterns we should NOT borrow](#6-the-4-patterns-we-should-not-borrow)
- [7. Convergent ideas across all three references](#7-convergent-ideas-across-all-three-references)
- [8. Updated memgc architecture (Claude + OpenClaw)](#8-updated-memgc-architecture-claude--openclaw)
- [9. Open questions the brainstorm still needs to settle](#9-open-questions-the-brainstorm-still-needs-to-settle)

---

## 1. What OpenClaw Dreaming does, in one paragraph

OpenClaw's Dreaming is a background consolidation pipeline that runs on
a cron schedule (default `0 3 * * *` — 3am daily) inside the
`memory-core` plugin. A single sweep runs three cooperative phases
in order — **Light** → **REM** → **Deep**. The Light phase sorts and
stages recent short-term signals + redacted session transcripts. The REM
phase reflects on themes and recurring ideas without touching durable
storage. The Deep phase scores candidates against a six-component
weighted formula plus three threshold gates (`minScore`,
`minRecallCount`, `minUniqueQueries`), rehydrates the source files,
and promotes survivors into `MEMORY.md`. Dreaming-generated narrative
output lands in a "Dream Diary" (`DREAMS.md`), explicitly not promotable.
The whole feature is opt-in (`dreaming.enabled: false` by default) and
exposes operator levers via slash commands, CLI flags, and a Dreams UI
tab with a distinct "grounded" lane for staged historical-replay entries.

---

## 2. The 3-phase model (Light / Deep / REM)

OpenClaw's biggest naming move: **borrow the biological-sleep metaphor.**
Three phases with clean roles, exactly one phase writes durable state.

| Phase | Purpose | Durable write? | LLM? |
|---|---|---|---|
| **Light** | Sort and stage recent short-term material | No | No (dedup + staging only) |
| **REM** | Reflect on themes and recurring ideas | No | Yes (best-effort subagent for diary) |
| **Deep** | Score and promote durable candidates | Yes — appends `MEMORY.md` | No (scoring is weighted math + thresholds) |

Phases run in order. Light feeds REM with staged candidates. REM produces
reinforcement signals (and a diary entry). Deep reads both + the
short-term recall state, scores, and promotes.

**Three key architectural properties:**

1. **Light and REM are reversible** — they don't touch durable storage.
   Operators can re-run them without state-machine consequences.
2. **Deep is the *only* phase that promotes** — single point of mutation
   makes the change boundary obvious and auditable.
3. **REM output is *deliberately not promotable*** — the narrative diary
   exists for human reading in the Dreams UI, not as a source of
   long-term facts. Only grounded snippets (from real conversations) can
   become `MEMORY.md` entries. The LLM-generated reflections stay in
   `DREAMS.md`.

The third property is the most important architectural lesson: **LLM
output and grounded facts are stored in separate lanes**, with policies
that prevent the model from promoting its own synthesis into durable
memory. This is anti-hallucination by construction.

**ASCII flow:**

```
                  Recent daily files
                  Recall traces
                  Redacted transcripts
                          │
                          ▼
                  ┌──────────────────┐
                  │   LIGHT PHASE    │
                  │  - Dedup         │
                  │  - Stage         │
                  │  - Reinforce     │
                  │  No durable write│
                  └────────┬─────────┘
                           │
                           ▼
                  ┌──────────────────┐
                  │    REM PHASE     │
                  │  - Themes        │
                  │  - Reflections   │
                  │  - Diary entry   │
                  │  No promotion!   │
                  │  → DREAMS.md     │
                  └────────┬─────────┘
                           │
                           ▼
                  ┌──────────────────┐
                  │   DEEP PHASE     │
                  │  - 6-comp score  │
                  │  - 3-gate thresh │
                  │  - Rehydrate     │
                  │  - Promote       │
                  │  → MEMORY.md     │
                  └──────────────────┘
```

---

## 3. Deep ranking — the 6 weighted signals

| Signal              | Weight | What it measures |
|---------------------|--------|------------------|
| **Frequency**       | 0.24   | How many short-term signals the entry accumulated |
| **Relevance**       | 0.30   | Average retrieval quality for the entry |
| **Query diversity** | 0.15   | Distinct query/day contexts that surfaced it |
| **Recency**         | 0.15   | Time-decayed freshness score |
| **Consolidation**   | 0.10   | Multi-day recurrence strength |
| **Conceptual richness** | 0.06 | Concept-tag density from snippet/path |

**This is the same 6-signal formula that memgc's PLAN.md cited as the
"Rust M7b prototype" we partially ported.** OpenClaw is the production
implementation we lifted from in concept. memgc's v0.4.0 has 4 of these
six; the deferred two (relevance + query diversity) are *exactly* the
ones OpenClaw weights highest (0.30 + 0.15 = 0.45 of the score). Half
the signal is missing today.

Plus three threshold gates (AND-of-gates, not OR):

```
promote(entry) =
    score(entry)        ≥ minScore
  AND recall_count(entry) ≥ minRecallCount
  AND unique_queries(entry) ≥ minUniqueQueries
```

**Multi-gate is structurally more robust than single-threshold:**

- A high score from one giant frequency spike (one popular memory)
  doesn't auto-promote — it must also be recalled across distinct queries.
- A diverse-recall memory that's still very fresh doesn't auto-promote —
  it must accumulate enough total recalls.
- A long-tail rarely-recalled memory that scores high on conceptual
  richness alone doesn't auto-promote.

memgc today uses a single `threshold` gate. Multi-gate is a clear borrow.

Also: **phase reinforcement.** Light and REM phase hits add a
recency-decayed boost from `memory/.dreams/phase-signals.json` to the
Deep score. The graph is bidirectional — earlier phases produce
side-signals that influence the durable-write phase, even though they
don't directly write themselves.

---

## 4. Side-by-side: Claude Dreams ↔ OpenClaw Dreaming ↔ memgc

| Dimension | Claude Dreams | OpenClaw Dreaming | memgc dreaming() today |
|---|---|---|---|
| **Pipeline shape** | Single async job, internally driven | 3 phases (Light/REM/Deep) in fixed order | Single sync function call |
| **Phases** | 1 (opaque LLM job) | 3 explicit + reinforcement loop | 1 (score + archive) |
| **LLM role** | Drives the whole pipeline | REM only (diary subagent); Deep is pure scoring | None |
| **Trigger** | Operator-created job | Cron schedule (default 3am daily) | Manual function call |
| **Default-on?** | Available always (beta) | Opt-in (`enabled: false`) | Always-available API |
| **Sessions in?** | 1-100 sessions per dream | Redacted transcripts ingested into Light | Not retained |
| **Mutation model** | Read-only input, new output store | In-place mutation of `MEMORY.md` | In-place mutation |
| **Reversibility** | Discard output store | `rem-backfill --rollback`, `--rollback-short-term` | None |
| **Score model** | Opaque (LLM internal) | 6 components + phase reinforcement + 3-gate | 4 components + 1 threshold |
| **Operator output** | New memory store + session events | `MEMORY.md` + `DREAMS.md` narrative + UI + per-phase reports | `DreamStats` return |
| **Operator levers** | `instructions` string | Slash commands, CLI subcommands, JSON config | Function parameters |
| **Explain a decision** | Not exposed | `openclaw memory promote-explain "..."` | Not supported |
| **LLM-output vs grounded** | Implicit | Explicit separation (grounded lane in UI) | N/A (no LLM output) |
| **Insight mining** | Yes ("new insights surfaced") | Yes (REM themes/reflections) | No |
| **Storage** | Internal API + memory store | File-based: `MEMORY.md`, `DREAMS.md`, `memory/.dreams/` | SQLite tables |
| **Cancellation** | First-class `cancel()` API | Block-on-heartbeat (status: blocked) | Ctrl-C |

**The three converge on three things and diverge on three things.**

**Convergent (all three agree):**

1. Old simple "threshold-then-delete" is insufficient — the redesign
   needs multiple signals.
2. Operator needs *some* per-deployment lens (instructions, slash
   commands, function kwargs).
3. Some output should be reviewable before promotion (Claude's discard,
   OpenClaw's rollback, memgc's `dry_run`).

**Divergent (the three disagree):**

1. **Phase structure.** Claude = opaque. OpenClaw = 3 named biological
   phases. memgc-today = none. memgc-redesign (per my Phase 1-6 sketch)
   = explicit but unmarked phases.
2. **Mutation model.** Claude = new output store. OpenClaw = in-place +
   reversible backfill. memgc-today = in-place.
3. **LLM role.** Claude = LLM drives everything. OpenClaw = LLM in REM
   only, Deep is pure math. memgc-today = no LLM. memgc-redesign = LLM
   in the Judge + Insight phases, math in Score + Cluster.

---

## 5. The 7 patterns worth borrowing (ranked)

| # | Pattern | What it gives us | Recommended? |
|---|---|---|---|
| 1 | **Three-gate promotion (minScore + minRecallCount + minUniqueQueries)** | Robustness against single-signal noise; mirrors how mature consolidation systems guard against false positives. Single biggest score-model upgrade. | **✅ Must-have** |
| 2 | **Port the deferred relevance + query-diversity signals** | Restores ~45% of the score signal that's structurally missing in v0.4.0. Pairs with the OpenClaw formula directly. Requires schema (memory_recall_log). | **✅ Must-have** |
| 3 | **Three-phase grouping metaphor (Light/REM/Deep)** | Operator-friendly mental model. memgc's 6 internal phases naturally group: Light = Copy+Load, REM = Insight Mining, Deep = Score+Cluster+Judge+Commit. | **✅ Must-have** |
| 4 | **Separate LLM-output lane from grounded lane** | Anti-hallucination by construction. REM-generated narrative cannot promote into long-term storage; only grounded facts can. memgc gains a `Memory.kind ∈ {extracted, summary, insight, narrative}` column with a promotion rule. | **✅ Must-have** |
| 5 | **Explain-a-decision CLI / method** | `mc.explain(memory_id)` or `mc.explain(query="...")` returns the per-component score breakdown + the gate it failed + the LLM judge's reason. Massively improves debuggability. | **✅ Recommended** |
| 6 | **Narrative Dream Diary as an output artifact** | A human-readable "what happened in last night's dream" file alongside the output DB. Boosts operator confidence; explains why N memories died. | **✅ Recommended** |
| 7 | **Phase reinforcement loop (earlier phases boost later scoring)** | Insights from REM influence next Deep's scoring. Long-term: the memory store self-tunes via the reinforcement signal. Complex but powerful. | ⚠️ V2 — sequence after V1 ships |

### Pattern-by-pattern translation

#### Borrow 1 — Three-gate promotion

memgc today archives by `score < threshold`. Replace with AND-of-gates:

```python
def should_archive(memory: Memory, score: float, signals: RecallSignals) -> bool:
    return (
        score < score_threshold
        AND memory.recall_count < min_recall_count
        AND signals.unique_query_count < min_unique_queries
    )
```

Per CLAUDE.md "power first, pricing later" the default values should
target *modest* archiving (don't bias toward aggressive forgetting):

```python
MIN_SCORE_TO_KEEP = 0.10         # below this AND below the other two → archive
MIN_RECALL_COUNT_TO_KEEP = 1     # any recall at all → save (until proven otherwise)
MIN_UNIQUE_QUERIES_TO_KEEP = 1   # any distinct query → save
```

The `MIN_RECALL_COUNT_TO_KEEP = 1` is the safety bias: any memory that's
ever been recalled survives. The first dream after ingestion (no recalls
yet) operates with all-three-gates-failed → archives only the
deep-frozen rows.

#### Borrow 2 — Port the deferred signals

OpenClaw's two top-weighted signals are exactly the two memgc deferred at
the language switch. Bring them back:

**Relevance (weight 0.30):** average per-recall similarity score.

```sql
-- New table — every recall hit logs its query and the cosine match
CREATE TABLE memory_recall_log (
    memory_id   TEXT NOT NULL REFERENCES memory(id),
    query_hash  TEXT NOT NULL,            -- sha1 of normalized query
    cosine      REAL NOT NULL,            -- vec similarity at the moment of recall
    ts          TEXT NOT NULL,
    PRIMARY KEY (memory_id, query_hash, ts)
);
CREATE INDEX idx_memory_recall_log_memory ON memory_recall_log(memory_id);

-- Score component
relevance = AVG(cosine) WHERE memory_id = ?   -- 0 if no recalls
```

**Query diversity (weight 0.15):** distinct query contexts the memory
surfaced for.

```sql
-- Same table covers it
diversity_raw = COUNT(DISTINCT query_hash) WHERE memory_id = ?
diversity = min(diversity_raw / 5.0, 1.0)   -- saturates at 5 distinct queries
```

This requires `_recall()` to start logging hits in `memory_recall_log`.
One INSERT per recall result; bounded by `k_pool=40` per question →
~40 inserts per `answer()` call.

After borrow, memgc's score has 6 components (or 7 if we also wire the
extract-time importance from Gap F):

| # | Component | Weight | Source |
|---|---|---|---|
| 1 | Frequency | 0.22 | recall_count |
| 2 | Relevance | 0.28 | mean cosine from memory_recall_log |
| 3 | Recency | 0.15 | exp(-ln2 · age / h) |
| 4 | Query diversity | 0.13 | distinct query_hash / 5 |
| 5 | Consolidation | 0.10 | (version - 1) / 5, now correctly wired |
| 6 | Conceptual richness | 0.07 | (entity_count - 1) / 5, excluding speaker |
| 7 | Importance | 0.05 (optional) | extract-time LLM 0-1 score |
| **sum** | | **1.00** | enforced |

These weights are a starting point — bench-validated final values come
from the v1.0 LoCoMo run.

#### Borrow 3 — Three-phase grouping

Re-group memgc's 6-phase pipeline (from
[DREAMING_CLAUDE_STUDY.md §5](DREAMING_CLAUDE_STUDY.md#5-revised-memgc-architecture-claude-inspired))
under the biological-sleep metaphor:

```
┌─────────────────────────────────────────────────────────────┐
│  LIGHT  (no LLM, no durable write)                          │
│   Phase 0. Copy input → working DB                          │
│   Phase 1. Load memories + sessions                         │
│   Phase 2. Score + pre-filter                               │
└─────────────────────────────────┬───────────────────────────┘
                                  │
                                  ▼
┌─────────────────────────────────────────────────────────────┐
│  REM  (LLM-driven, no promotion, reflection only)           │
│   Phase 3. Cluster                                          │
│   Phase 5. Insight mining (Borrow 2 from Claude study)      │
│   → narrative Dream Diary                                   │
└─────────────────────────────────┬───────────────────────────┘
                                  │
                                  ▼
┌─────────────────────────────────────────────────────────────┐
│  DEEP  (commits to working DB)                              │
│   Phase 4. LLM Judge (per cluster: KEEP/ARCHIVE/MERGE/PRUNE) │
│   Phase 6. Commit transaction in working DB                 │
│   → working DB returned as new memgc store                  │
└─────────────────────────────────────────────────────────────┘
```

The metaphor isn't just naming — it dictates the *promotion policy*:

- **Light cannot promote.** No archive, no insert.
- **REM cannot promote.** Insights generated here are *candidate* facts
  (kind="insight" or "narrative"), stored in `dream_log` but not in
  `memory` proper. They become eligible only after the *next* dream's
  Deep phase scores them and they pass the multi-gate.
- **Deep is the only phase that mutates the working DB.** The change
  boundary is one transaction.

#### Borrow 4 — Separate LLM-output from grounded

Add a `kind` column to `Memory`:

```python
MemoryKind = Literal["extracted", "summary", "insight", "narrative"]

class Memory(BaseModel):
    ...
    kind: MemoryKind = "extracted"
```

- `extracted` — produced by `extract()` from a real session message.
  Eligible for recall and Deep promotion.
- `summary` — produced by `consolidate()`. Eligible for recall.
- `insight` — produced by REM phase. **NOT eligible for recall**
  until promoted by Deep on a later dream. Stored in a holding table
  (`memory_candidate`) or in `memory` with `status='pending'`.
- `narrative` — Dream Diary entries. **Never eligible for recall.**
  Stored separately (`dream_diary` table).

Recall queries become:

```sql
SELECT ... FROM memory
WHERE status = 'active'
  AND kind IN ('extracted', 'summary')    -- only grounded
  ...
```

This is the anti-hallucination guardrail. LLM-generated insights can't
inject themselves into the answer pipeline until they've been
multi-gate-scored and approved.

#### Borrow 5 — Explain-a-decision

A new public method (allowed beyond the 5 primitives — it's introspection
scaffolding, not a category variant):

```python
def explain(self, memory_id: str) -> MemoryExplanation: ...

@dataclass(frozen=True)
class MemoryExplanation:
    memory_id: str
    score_components: dict[str, float]    # per-component score breakdown
    weighted_score: float
    gates: dict[str, GateResult]          # min_score / min_recall / min_queries
    would_archive: bool
    last_dream_decision: str | None       # KEEP/ARCHIVE/MERGE/PRUNE if dreamed
    last_dream_reason: str | None
    last_dreamed_at: str | None
```

Operator usage:

```python
e = mc.explain("memory-id-here")
print(e)
# Memory abc123: score=0.082 (would_archive=True)
#   Components:
#     frequency=0.0 (rc=0) recency=0.142 (age=180d)
#     relevance=0.0 (no recall logs)
#     diversity=0.0 (no distinct queries)
#     consolidation=0.0 (version=1)
#     conceptual=0.167 (1 entity)
#     importance=N/A (extract-time signal not wired)
#   Gates:
#     score < 0.10 → fails MIN_SCORE_TO_KEEP (would archive)
#     recall_count(0) < 1 → fails MIN_RECALL_COUNT_TO_KEEP
#     unique_queries(0) < 1 → fails MIN_UNIQUE_QUERIES_TO_KEEP
#   Last dream: 2026-05-10
#     Decision: ARCHIVE
#     Reason: "Cold isolated factoid, no recall pattern, single entity tag"
```

This is **the** debugging tool. Every "why did this get archived?" or
"why isn't this getting archived?" question has a one-line answer.

#### Borrow 6 — Narrative Dream Diary

Alongside the working output DB, emit a Dream Diary markdown file:

```
memory.dreamed.db          ← the output DB (Phase 6)
memory.dreamed.diary.md    ← narrative artifact (Borrow 6)
```

Contents:

```markdown
# Dream Diary — 2026-05-16T03:00:00Z

Dream id: drm_01HVR... | source: memory.db | output: memory.dreamed.db

## Summary
- Scanned: 1,247 memories
- Archived: 83 (6.7%)
- Merged: 12 clusters → 12 canonical + 47 archived
- New insights: 4
- Elapsed: 9.2s

## Themes mined (REM phase)
1. "Q4 deadline anxiety" — 7 memories from June-September clustered around
   project-end-of-year pressure. Insight #1 captures this as a recurring
   thread.
2. "Coffee-shop preferences" — Alice and Bob discussed coffee in 4
   separate conversations; Insight #2 captures the consolidated
   preference.

## Notable archives
- "User said cat's name is Mittens" (created 2024-06) — superseded by
  newer memory dated 2024-09 saying the cat's name was changed to
  Mochi. Old memory archived as stale.
- 3 duplicate memories about "favorite sushi place" merged into one
  canonical memory.

## Insights surfaced (candidates — pending next dream's Deep scoring)
1. "Alice's productivity drops in afternoons" — derived from 6 sessions
   where Alice mentioned tiredness post-2pm.
2. ...
```

Stored alongside the output DB; the operator promotes the DB and either
keeps or discards the diary. Per CLAUDE.md "Dreaming-generated diary
artifacts are excluded from short-term promotion" — the diary never
auto-promotes; it's documentation.

#### Borrow 7 — Phase reinforcement loop (V2)

OpenClaw's Light + REM phases write to `phase-signals.json` which the
Deep phase reads as a small boost. Translation to memgc: REM (insight
mining) produces "candidate strengths" that the next dream's Phase 2
score reads.

This is a feedback loop — the memory store self-tunes over multiple
dream cycles. Powerful but adds complexity (state file, decay schedule,
operator-debuggability layer). **Defer to V2.** V1 ships a clean linear
pipeline with no cross-dream state.

---

## 6. The 4 patterns we should NOT borrow

| # | Pattern | Why it doesn't fit memgc |
|---|---|---|
| 1 | **Built-in cron scheduler** | memgc is a library, not a long-running service. Operators schedule with their own cron / Kubernetes CronJob / Airflow / Lambda. Docs show an example crontab; the library doesn't ship a scheduler. |
| 2 | **Slash commands (`/dreaming on/off/status`)** | No agent platform — no slash command layer. Operators call `mc.dreaming(...)` from code. |
| 3 | **`dreaming.enabled: false` default** | memgc has nothing to enable — calling `mc.dreaming()` IS the trigger. The OpenClaw model assumes always-on cron; we don't. |
| 4 | **Markdown-file-based persistence (`MEMORY.md`, `DREAMS.md`)** | memgc is DB-native (sqlite-vec + FTS5). The agent doesn't edit memory by reading/writing files; it queries via `_recall()`. The file model fits OpenClaw because their agent reads `MEMORY.md` as a prompt prefix; memgc's recall is structured. |

Two of these (1 and 4) are *structural* differences between an
agent-platform plugin and a Python library. Two (2 and 3) are consequences
of those structural differences.

---

## 7. Convergent ideas across all three references

The strongest signal in any architectural choice is "what do multiple
independent implementations all do the same way?"

| Idea | memgc-today | Claude Dreams | OpenClaw | Decision |
|---|---|---|---|---|
| **Sessions as input** | ❌ | ✅ | ✅ | **Adopt** — schema addition; persist sessions in extract() |
| **Operator-supplied focus/instructions** | weights only | ✅ free-text | ✅ JSON config + CLI flags | **Adopt** — `instructions` parameter (Claude pattern) |
| **Reviewable output before promotion** | ❌ (mutation only) | ✅ new store | ✅ `rem-backfill` rollback | **Adopt** — new output DB (Claude pattern) |
| **Insight mining (synthesize new facts)** | ❌ | ✅ | ✅ (REM phase) | **Adopt** — Phase 5 in our redesign |
| **Multi-signal scoring (not single threshold)** | 4 components, single threshold | ✅ (LLM-internal) | ✅ 6 components + 3 gates | **Adopt** — 6 components + 3 gates (OpenClaw pattern) |
| **Explainable decisions** | ❌ | ✅ events stream | ✅ `promote-explain` CLI | **Adopt** — `mc.explain(memory_id)` method |
| **Anti-hallucination separation (LLM-output ≠ grounded)** | n/a (no LLM) | implicit | ✅ explicit lanes | **Adopt** — `Memory.kind` column |
| **Per-call audit log of decisions** | DreamStats only | dream resource | ✅ phase reports + diary | **Adopt** — `dream_log` + `dream_decision` tables |
| **Multiple atomic phases with named roles** | 1 phase | 1 opaque phase | ✅ Light/REM/Deep | **Adopt** — group our 6 internal phases under Light/REM/Deep names |
| **Distinguish reflection from promotion** | n/a | implicit | ✅ REM never promotes | **Adopt** — REM phase produces candidates only, Deep promotes |

**Eight ideas are unanimous across both LLM-platform implementations.**
That's strong signal. Any v1.0 memgc dreaming() that ships without those
eight ideas is structurally behind the field.

---

## 8. Updated memgc architecture (Claude + OpenClaw)

Bringing together [DREAMING_CLAUDE_STUDY.md §5](DREAMING_CLAUDE_STUDY.md#5-revised-memgc-architecture-claude-inspired)
plus the OpenClaw borrows above:

```
                  mc.dreaming(
                      into="memory.dreamed.db",
                      diary="memory.dreamed.diary.md",
                      instructions="...",
                      sessions=["sess_a", ...],
                      gates=PromotionGates(...),
                      weights=ScoreWeights(...),
                      verbose=True,
                      on_event=on_event,
                  )
                          │
        ┌─────────────────┴───────────────────────────────┐
        │                                                 │
        │   ┌────────── LIGHT (no LLM, no promotion) ──┐  │
        │   │ 0. Copy source.db → into.db              │  │
        │   │ 1. Load memories + linked sessions       │  │
        │   │ 2. 6-component score + pre-filter        │  │
        │   └──────────────────────────────────────────┘  │
        │                       │                         │
        │                       ▼                         │
        │   ┌────────── REM (LLM-driven, no promote) ──┐  │
        │   │ 3. Cluster border+cold by entity+cosine  │  │
        │   │ 5. Insight mining from sessions          │  │
        │   │  → kind="insight" candidates             │  │
        │   │  → narrative diary entries (DREAMS.md-ish) │ │
        │   └──────────────────────────────────────────┘  │
        │                       │                         │
        │                       ▼                         │
        │   ┌────────── DEEP (LLM judge, commits) ──────┐ │
        │   │ 4. LLM Judge per cluster                   │ │
        │   │     (KEEP / ARCHIVE / MERGE / PRUNE)       │ │
        │   │ 4a. Promotion gates (Borrow 1, OpenClaw):  │ │
        │   │     score ≥ min_score                      │ │
        │   │     AND recall_count ≥ min_recall          │ │
        │   │     AND unique_queries ≥ min_queries       │ │
        │   │ 6. Commit transaction in into.db           │ │
        │   │     - Insert canonicals (kind="summary")   │ │
        │   │     - Archive doomed                       │ │
        │   │     - Insert insights as kind="insight"    │ │
        │   │       in pending state (not recallable)    │ │
        │   │     - Append dream_log + dream_decision    │ │
        │   │     - Emit diary.md                        │ │
        │   └──────────────────────────────────────────┘  │
        │                                                 │
        └─────────────────────┬───────────────────────────┘
                              │
                              ▼
                       Dream(status="completed",
                             output_path=into.db,
                             diary_path=diary.md,
                             stats=DreamStats(...),
                             on_event=streamed)
```

Cost model:

| Phase | LLM | Wall time |
|---|---|---|
| Light (0,1,2) | 0 | ~150ms |
| REM (3, 5) | S LLM calls (S = session count, parallel) | ~3-8s |
| Deep (4, 6) | K LLM calls (K = cluster count, parallel) | ~3-8s |
| **Total** | **K + S parallel** | **~6-15s** |

Typical K = 5-50, S = 0-20. Tens of LLM calls per dream, not hundreds.

---

## 9. Open questions the brainstorm still needs to settle

Updated for the Claude+OpenClaw-borrowed architecture:

1. **Multi-gate defaults — conservative or aggressive?**
   - Conservative: `min_recall_count=1`, `min_unique_queries=1` → any
     recall protects. Almost nothing archives until memories sit
     unused for long stretches.
   - Aggressive: `min_recall_count=3`, `min_unique_queries=2` → only
     well-cycled memories survive.
   - **My recommendation:** start conservative, let operators tune via
     `mc.dreaming(gates=PromotionGates(...))`. Bench validates the
     defaults.

2. **Insight candidates — separate table or `status='pending'`?**
   - Separate `memory_candidate` table: never confuses with `memory`.
     Two queries to find facts.
   - Same `memory` table with `status='pending'`: one queryable surface.
     Risk: someone forgets to filter `status='active' AND kind != 'insight'`.
   - **My recommendation:** same table, `kind` column does the gating
     (recall queries filter `kind IN ('extracted', 'summary')`).
     Simpler.

3. **Diary file — markdown or YAML or structured JSON?**
   - Markdown: human-readable, copy-pasteable into Slack/email.
   - YAML: machine-parseable, fits memgc's `consolidate()` shape.
   - JSON: easiest for downstream tooling.
   - **My recommendation:** markdown with a small YAML frontmatter for
     metadata (dream_id, timestamps, counts). Best of both.

4. **memory_recall_log — write every recall or sample?**
   - Every recall: ~40 rows per `answer()` call. Storage cost
     accumulates fast.
   - Sample: log 1 in N recalls.
   - **My recommendation:** every recall, with a retention policy
     (`dreaming(prune_recall_log_older_than_days=30)` or similar).
     Sampling biases the relevance signal.

5. **Multi-tenant scope_id — defer or in v1.0?**
   - Defer per CLAUDE.md "multi-tenancy is not in v0.1/v0.2."
   - Add now since the schema is already changing.
   - **My recommendation:** defer. We're already breaking enough.

6. **Postgres tier-2 — V1 or follow-up?**
   - V1: the new schema (`session`, `session_message`, `memory_provenance`,
     `dream_log`, `dream_decision`, `memory_recall_log`) ships in
     SQLite. Postgres adapter follows separately.
   - Both: build the Storage Protocol additions in parallel.
   - **My recommendation:** SQLite only in V1. Postgres adapter is a
     parallel work-track once the SQLite shape stabilizes.

7. **Backwards compat — clean break or transitional shim?**
   - Clean break: v1.0.0, breaking changes to `dreaming()` return type
     and signature. Migration is one-liner.
   - Transitional shim: keep old `dreaming()` returning `DreamStats`,
     add new `dreaming_v2()` returning `Dream`.
   - **My recommendation:** clean break per CLAUDE.md "sharpening trumps
     backwards-compat." v0.4.x stays for users who can't migrate;
     v1.0.0 is the new world.

---

## 10. Deep study — what the full OpenClaw memory architecture teaches

The single `/concepts/dreaming` page documents the *phase model*. Going
deeper into `/concepts/memory`, `/concepts/memory-search`, `/cli/memory`,
`/reference/memory-config`, and `/reference/session-management-compaction`
exposes five additional patterns worth borrowing into memgc's redesign,
plus four patterns about memgc *adjacent to dreaming* (recall, embedding,
compaction) that the deep study unexpectedly surfaced.

### 10.1 Three-tier durability framing (not just "active vs archived")

OpenClaw classifies memory into **three durability tiers**, each with a
distinct file/directory:

| Tier | OpenClaw location | What lives there | Promotable? |
|---|---|---|---|
| **Active / working session** | session transcript JSONL | Live agent conversation messages | indirectly — extracted facts can become short-term |
| **Short-term** | `memory/YYYY-MM-DD.md`, `memory/.dreams/` | Today's extracted facts, dreaming staging signals | yes — Deep phase promotes survivors |
| **Long-term durable** | `MEMORY.md` | Curated, score-and-gate-passed facts | terminal — manually removed only |
| **Dream diary** | `DREAMS.md`, `memory/dreaming/<phase>/YYYY-MM-DD.md` | Narrative output of REM / Deep phases | **never** — diary is human-readable, not a promotion source |

**Lessons for memgc:**

- Our current model has *one* active tier (the `memory` table) + archive.
  No distinction between "just extracted, not yet validated" and "battle-tested
  long-term fact."
- The redesign should distinguish **short-term (provisional)** memories
  from **long-term (promoted)** memories. Concretely:
  - `Memory.kind="extracted"` + `Memory.status="active"` + `Memory.promoted_at=None` ← short-term
  - `Memory.kind="extracted"` + `Memory.status="active"` + `Memory.promoted_at=<iso>` ← long-term
- The `dreaming()` Deep phase promotes by setting `promoted_at`. Recall
  *can still surface short-term* memories (they're useful), but their
  weight in the score model differs, and they're eligible for fast
  archival until promoted.
- This makes the "intelligent decay" claim concrete: **decay only kicks
  in on the un-promoted slice**; promoted memories enjoy long retention.

### 10.2 The `--apply` pattern beats `dry_run=True`

OpenClaw's CLI: `memory promote` is preview by default; `memory promote
--apply` actually writes. memgc today: `mc.dreaming()` writes by default;
`mc.dreaming(dry_run=True)` previews.

**OpenClaw's default is safer.** It mirrors `git`, `terraform`, `kubectl`
diff-then-apply discipline. memgc should invert:

```python
# Default: preview only (no mutation)
dream = mc.dreaming(into="memory.dreamed.db", instructions="...")
# dream.output_path exists but archive set is suggested, not applied?
# Actually — with the Claude borrow of "new output DB", the output IS the
# preview. The question is whether the operator promotes the output DB.

# So memgc's natural mapping is:
# - mc.dreaming() ALWAYS produces an output DB (the preview)
# - The operator promotes by attaching to that DB instead of the original
# - No `--apply` flag needed; the new-DB pattern is the preview pattern
```

Conclusion: the Claude borrow of "read-only input, materialized output"
*subsumes* the `--apply` pattern. Both are different expressions of the
same idea ("look before you commit"). memgc adopts the Claude form.

### 10.3 CLI as first-class operator surface

OpenClaw exposes dreaming via a real CLI subcommand tree:

```
openclaw memory status [--deep] [--fix] [--index]
openclaw memory index [--force]
openclaw memory search "query" [--max-results N] [--min-score S] [--json]
openclaw memory promote [--apply] [--limit N] [--min-score S]
                        [--min-recall-count N] [--min-unique-queries N]
                        [--include-promoted] [--json]
openclaw memory promote-explain <selector> [--json]
openclaw memory rem-harness [--include-promoted] [--json]
openclaw memory rem-backfill --path PATH [--grounded] [--stage-short-term]
                              [--rollback] [--rollback-short-term]
```

memgc today: zero CLI. Operators write Python. **This is friction for
the "self-hostable" pitch** — production operators expect to wire a cron
to a shell command, not a Python file.

**Borrow for memgc v1.1+:** a `python -m memgc` CLI mirroring the most
important subcommands:

```bash
python -m memgc dream --db memory.db --into memory.dreamed.db \
    --instructions "Focus on coding-style preferences" \
    --apply                       # default = preview only

python -m memgc explain --db memory.db <memory-id-or-snippet>

python -m memgc status --db memory.db [--deep] [--fix]

python -m memgc search --db memory.db "query" --max-results 5
```

Status: **defer to v1.1 unless brainstorm escalates.** v1 ships the
Python API; the CLI is a wrapper that builds on it.

### 10.4 Operator-friendly `status` command (with `--deep` and `--fix`)

OpenClaw's `memory status` is a probe:
- `--deep` does live embedding + semantic-search work (real probe, not metadata check)
- `--fix` repairs stale recall locks and normalizes metadata
- `--json` for tooling

memgc has nothing like this. Operators today have no way to verify
"my DB is healthy" without writing a test script.

**Borrow:** add `mc.health(deep=False, fix=False) → HealthReport` —
returns counts, embedding round-trip latency, vec/FTS query health,
schema-version check, lock state. With `fix=True`, repairs stale state.
Aligns with the CLAUDE.md "single-pane dashboard" rule — one method,
all signals.

Status: **v1 if cheap, v1.1 if expensive.** A bare `health()` method is
a tiny add; full `--deep` probing can defer.

### 10.5 `promote-explain` matches by selector, not just ID

OpenClaw's `promote-explain <selector>` accepts:
- A candidate key
- A path fragment
- A snippet of text

It does fuzzy matching against the candidate set. **Operators rarely
know memory IDs**; they remember snippets or topics.

**Borrow:** `mc.explain(selector: str)` — selector can be a memory ID
(UUID), a text snippet (substring match against `Memory.text`), or an
entity name (matches via `memory_entity` JOIN). Returns the same
`MemoryExplanation` from [§5 Borrow 5](#borrow-5--explain-a-decision),
plus an `ambiguous` field if the selector matched multiple memories.

```python
mc.explain("router vlan")  # matches by snippet
mc.explain(entity="Alice")  # all Alice-tagged
mc.explain(memory_id="abc123")  # exact ID
```

### 10.6 OpenClaw HIDES phase thresholds + weights from config — and ships them anyway

The deep config reference deliberately says:

> "Phase policy, thresholds, and storage behavior are internal
> implementation details (not user-facing config)."

Operators can override the *cadence* and *Diary model*, but **cannot
tune the 6 weights, the 3 promotion gates, or the phase thresholds via
config**. They're hard-coded.

**This is the opposite of memgc's current ethos.** memgc exposes
`ScoreWeights(...)` and `threshold=...` as public parameters. The
OpenClaw position is: *we've calibrated; don't fiddle.*

There's a real trade-off:

| Approach | Pro | Con |
|---|---|---|
| **Expose tuning knobs** (memgc today) | Operators tune for their data shape. Bench-driven optimization possible. | Encourages cargo-culting bad weights. Default goes uncalibrated for typical data (Gap A). |
| **Hide tuning knobs** (OpenClaw) | One blessed config that the library can iterate. No "wrong tuning" support burden. | Operators with unusual data can't adjust. |

**My recommendation for memgc:** **expose them but mark as `_experimental`**.
Default ships calibrated and tested. Operators who tune do so knowingly:

```python
# Public, recommended
mc.dreaming(into="...")

# Public, allowed, but marked
mc.dreaming(into="...", _experimental_weights=ScoreWeights(...))
```

The leading underscore communicates "this is power-user territory." The
library doesn't make the operator guess; it also doesn't tempt them.

### 10.7 Memory-flush pattern (silent durable-write before compaction)

From `/reference/session-management-compaction`:

> "Before compaction becomes unavoidable, OpenClaw runs a silent
> NO_REPLY agentic turn to flush critical context to workspace files
> (e.g., memory/YYYY-MM-DD.md). This prevents compaction from erasing
> essential state."

**Translation to memgc dreaming:** before the Deep phase's archive
commit, run an LLM "flush" pass that re-extracts critical facts from
the archive-candidate set + their session provenance — promoting them
to long-term memory BEFORE archiving. Saves facts that scored cold by
the math but are still valuable in context.

**Cost:** +1 LLM call (per dream, not per cluster). Total stays bounded.

**Status:** worth considering as part of Phase 5 (Insight Mining) — the
"flush" is just an insight-mining pass scoped to archive candidates.
Same prompt family, different input set.

### 10.8 Operator-relevant patterns ADJACENT to dreaming (out of brainstorm scope but worth noting)

These came up in the deep study but belong to `answer()` and
`consolidate()`, not `dreaming()`. Listing here so they're not lost.

| Pattern | memgc location it would land | Effort | Value |
|---|---|---|---|
| **MMR (Maximal Marginal Relevance) diversity re-ranking** at recall time. `lambda=0.7` default. | `rerank.py` — add MMR pass on top of cross-encoder relevance | Small | Improves `answer.memories` diversity; reduces redundant evidence |
| **Temporal decay at recall time** (separate from dreaming half-life). `halfLifeDays=30` default. `MEMORY.md` (long-term) is exempt. | `storage.search_hybrid()` — multiply rank score by `exp(-ln2 · age / h)` for non-promoted rows | Small | Surfaces fresh facts in answer evidence; doesn't replace dreaming |
| **Hybrid weight tuning** `vectorWeight=0.7, textWeight=0.3` (OpenClaw weight fusion). memgc uses RRF (rank fusion). | `storage.search_hybrid()` — investigate whether weight-fusion outperforms RRF on memgc's LoCoMo bench | Medium | Worth one bench run |
| **Embedding cache** for repeated text→vector lookups. `maxEntries=50000`. | `embedding/bge.py` — add LRU cache keyed on text hash | Small | Speedup on `extract()` when sessions overlap |
| **Citations footer** in result rendering. `auto|on|off`. | `agent/prism.py` — add `[source: memory_id]` markers in `answer.text` | Small | Operator can audit which memory backed which assertion |
| **Memory flush pattern** (silent durable-write before compaction) | `consolidate.py` — extract critical facts before YAML compression | Medium | Lossy YAML compression with safety net |
| **Session indexing experimental** (`experimental.sessionMemory=true` adds "sessions" to recall sources) | Future tier — separate from dreaming | Large | Powerful but cross-cuts answer() |

These are *parallel investments* memgc could make. They're not part of
the dreaming brainstorm but ride alongside.

---

## 11. Final consolidated borrow list (Claude + OpenClaw, post-deep-study)

The merged list, ordered by cost-to-implement vs value:

| # | Borrow | Source | V1? | Notes |
|---|---|---|---|---|
| 1 | Read-only input, new output DB | Claude | ✅ Must | Subsumes `dry_run` + `--apply` patterns |
| 2 | Three-gate promotion (score + recall + diversity) | OpenClaw | ✅ Must | Multi-gate beats single threshold |
| 3 | Port relevance + query diversity signals (6 components) | OpenClaw | ✅ Must | Requires `memory_recall_log` table |
| 4 | Sessions/transcripts as input | Claude+OpenClaw | ✅ Must | Requires session retention schema |
| 5 | Free-form `instructions` parameter | Claude | ✅ Must | Per-deployment domain lens |
| 6 | Light/REM/Deep grouping metaphor | OpenClaw | ✅ Must | Cleaner narrative for 6 internal phases |
| 7 | Memory `kind` column (extracted/summary/insight/narrative) | OpenClaw | ✅ Must | Anti-hallucination separation |
| 8 | Three durability tiers (short-term vs long-term promoted) | OpenClaw | ✅ Must | `Memory.promoted_at` field |
| 9 | Insight mining as REM-phase candidate generation | Claude+OpenClaw | ✅ Must | Phase 5; produces kind="insight" candidates |
| 10 | Explain method with selector matching | OpenClaw | ✅ Must | `mc.explain(snippet_or_id)` |
| 11 | Narrative Dream Diary artifact | OpenClaw | ✅ Recommended | `memory.dreamed.diary.md` alongside DB |
| 12 | `Dream` return wrapper with lifecycle | Claude | ✅ Recommended | `status, output_path, stats, error` |
| 13 | Structured event stream on verbose | Claude | ✅ Recommended | `on_event=callback` |
| 14 | Discrete typed error states | Claude | ✅ Recommended | `DreamErrorType` enum |
| 15 | Health probe method | OpenClaw | ⚠️ V1 if cheap | `mc.health()` baseline + `deep=True` for live probes |
| 16 | Memory-flush pattern (re-extract before archive) | OpenClaw | ⚠️ V2 | Bundled into Phase 5 if it ships |
| 17 | Phase reinforcement loop | OpenClaw | ⚠️ V2 | Cross-dream feedback |
| 18 | CLI surface (`python -m memgc`) | OpenClaw | ⚠️ V1.1 | Wrapper on top of Python API |
| 19 | Async + cancel API | Claude | ⚠️ V2 | Sync only in V1 |
| 20 | List historical dreams | Claude+OpenClaw | ⚠️ V1.1 | Once `dream_log` table exists, `mc.list_dreams()` |

**V1 scope (10-14 = 5 borrows + the 9 must-haves above = 14 borrows total).** V2 / V1.1 deferred items: 5 more borrows.

---

## 12. The V1 architecture, locked-in form

After Claude + OpenClaw deep study, the v1.0 `mc.dreaming()` pipeline:

```
                  mc.dreaming(
                      into="memory.dreamed.db",
                      diary="memory.dreamed.diary.md",
                      instructions="Focus on user's medical history.",
                      sessions=["sess_a", "sess_b"],  # optional extra
                      gates=PromotionGates(
                          min_score=0.10,
                          min_recall_count=1,
                          min_unique_queries=1,
                      ),
                      _experimental_weights=None,  # power-user only
                      timeout_s=600,
                      verbose=True,
                      on_event=callback,
                  )
                          │
        ┌─────────────────┴─────────────────────────────────────┐
        │                                                       │
        │  ┌─── LIGHT (no LLM, no promotion) ───┐               │
        │  │ 0. Copy source.db → into.db (Borrow 1)             │
        │  │ 1. Load memories + linked sessions (Borrow 4)      │
        │  │ 2. Score 6 components + multi-gate pre-filter      │
        │  │    (Borrows 2, 3, 8)                               │
        │  │    → HOT, BORDER, COLD partition                   │
        │  └────────────────────────────────────┘               │
        │                  │                                    │
        │                  ▼                                    │
        │  ┌─── REM (LLM-driven, no promotion) ──┐              │
        │  │ 3. Cluster (entity + cosine)        │              │
        │  │ 5. Insight mining (Borrow 9)        │              │
        │  │    → kind="insight" candidates      │              │
        │  │    → narrative diary entries        │              │
        │  │      (Borrow 11)                    │              │
        │  └─────────────────────────────────────┘              │
        │                  │                                    │
        │                  ▼                                    │
        │  ┌─── DEEP (LLM judge, commits) ───────┐              │
        │  │ 4. LLM Judge per cluster            │              │
        │  │    Instructions-aware (Borrow 5)    │              │
        │  │    Decision: KEEP/ARCHIVE/MERGE/PRUNE│              │
        │  │ 4a. Multi-gate verification         │              │
        │  │     (no archive unless score AND    │              │
        │  │      recall_count AND queries fail) │              │
        │  │ 6. Commit transaction in into.db    │              │
        │  │    - Insert canonicals (kind=       │              │
        │  │      "summary")                     │              │
        │  │    - Promote survivors (set         │              │
        │  │      promoted_at)                   │              │
        │  │    - Archive doomed                 │              │
        │  │    - Insert insights as kind=       │              │
        │  │      "insight", status="pending"    │              │
        │  │    - Append dream_log,              │              │
        │  │      dream_decision (Borrows 10,12) │              │
        │  │    - Write diary.md (Borrow 11)     │              │
        │  └─────────────────────────────────────┘              │
        │                                                       │
        └─────────────────────┬─────────────────────────────────┘
                              │
                              ▼
                       Dream(
                           status="completed",
                           output_path=into.db,
                           diary_path=diary.md,
                           stats=DreamStats(...),
                           started_at=..., ended_at=...,
                           error=None,
                       )

  + mc.explain(memory_id_or_snippet) → MemoryExplanation  (Borrow 10)
  + mc.health(deep=False, fix=False) → HealthReport       (Borrow 15)
```

**Cost: K + S LLM calls (~10-70 total per dream), wall time ~5-15s.**

**Closes all 7 gaps in [DREAMING_FLOW.md](DREAMING_FLOW.md):**

| Gap | How v1 closes it |
|---|---|
| A. Entity floor → archives 0 | Multi-gate replaces single threshold; conceptual excludes speaker; `kind="extracted" AND NOT promoted_at` defines the eligible-for-archive set |
| B. Consolidation always 0 | `extract()` bumps `version` on dedup; consolidation component becomes real |
| C. No semantic signal | LLM Judge in Phase 4 sees clusters, can MERGE near-duplicates |
| D. Topic coverage erased | Coverage budget protects top-M per entity in Phase 3 |
| E. No restore path | Output DB pattern gives free rollback; never promote = original DB stays as it was |
| F. No importance signal | Extract-time LLM importance (optional v1) + Phase 4 judge sees instructions for domain lens |
| G. Orphan entity rows leak | Phase 6 commit DELETEs orphan memory_entity + entity_edge rows in the same transaction |

---

## Summary

Deep study of OpenClaw's full memory architecture exposed five more
borrows the dreaming page alone didn't surface, plus seven adjacent
patterns for the broader memgc system (recall + compaction).

After Claude + OpenClaw deep study, the v1.0 borrow scope is **14 borrows
in V1 + 6 deferred to V1.1/V2**. The merged architecture is a
3-phase-grouped, 6-internal-phase pipeline that closes all 7 gaps in
[DREAMING_FLOW.md](DREAMING_FLOW.md), keeps the public API to one method
(`dreaming()`) plus introspection scaffolding (`explain()`, `health()`),
and produces a reviewable output DB + narrative diary per call.

The brainstorm is at the **lock-architecture or continue-research**
inflection point. Continuing-research targets: Mem0's update/delete LLM
logic, Letta's memory layers, MemGPT's reflection model, Graphiti's
temporal-graph approach. **My recommendation:** lock the architecture
on what we have; the convergent patterns across Claude + OpenClaw are
strong enough signal. Diminishing returns on a third or fourth reference.
