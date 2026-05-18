# dreaming() — Claude Dreams study + revised architecture

How Anthropic's "Dreams" Research-Preview feature works, what's portable
to memgc-as-library, what to leave behind, and how the memgc dreaming()
architecture evolves once we borrow the right pieces.

This doc is the bridge between:

- [`DREAMING_FLOW.md`](DREAMING_FLOW.md) — visualizes the current v0.4.0
  pipeline and lists 7 gaps to close, with an initial 5-phase agentic
  redesign sketch.
- The eventual implementation spec in
  `docs/superpowers/specs/2026-05-16-agentic-dreaming-design.md`
  (written after the brainstorm settles).

Source for the Claude side: Anthropic Managed Agents docs, "Dreams"
(Research Preview, beta header `dreaming-2026-04-21`).
[Anthropic — Managed Agents → Memory → Dreams](https://docs.anthropic.com/managed-agents/build-persistent-memory/dreams).

---

## Index

- [1. What Claude Dreams does, in one paragraph](#1-what-claude-dreams-does-in-one-paragraph)
- [2. Side-by-side architecture comparison](#2-side-by-side-architecture-comparison)
- [3. The 8 patterns worth borrowing (ranked)](#3-the-8-patterns-worth-borrowing-ranked)
- [4. The 4 patterns we should NOT borrow (with reasons)](#4-the-4-patterns-we-should-not-borrow-with-reasons)
- [5. Revised memgc architecture (Claude-inspired)](#5-revised-memgc-architecture-claude-inspired)
- [6. API surface — three candidates](#6-api-surface--three-candidates)
- [7. Schema additions required](#7-schema-additions-required)
- [8. Compatibility, migration, version policy](#8-compatibility-migration-version-policy)
- [9. Open questions the brainstorm still needs to settle](#9-open-questions-the-brainstorm-still-needs-to-settle)

---

## 1. What Claude Dreams does, in one paragraph

A "Dream" is an asynchronous job that takes (1) a pre-existing memory store
and (2) one to 100 past session transcripts. The pipeline reads both,
produces a **new** memory store, and never modifies the input. The new
store contains: duplicates merged, stale/contradicted entries replaced with
the latest value, and new insights mined from the transcripts that the
original memory store didn't capture. The operator inspects the output
and decides whether to attach it to future sessions or discard it. Cost
scales linearly with input session count/length; models are `opus-4-7` or
`sonnet-4-6` only during preview. Free-form `instructions` (≤4096 chars)
let the operator narrow focus ("ignore one-off debugging notes," "prioritize
coding-style preferences"). The job has a lifecycle (`pending → running →
completed | failed | canceled`), a session_id that streams pipeline events,
and rich typed error states.

---

## 2. Side-by-side architecture comparison

| Dimension | Claude Dreams | memgc dreaming() today (v0.4.0) |
|---|---|---|
| **Mutation model** | **Read-only input, new output store.** Input never modified; output is a separate store. | **In-place mutation.** Rows `UPDATE`d to `status='archived'`. No new store. |
| **Inputs** | Memory store + 1-100 session transcripts | Memory store only. Transcripts not retained anywhere. |
| **Pipeline shape** | Async job: pending → running → terminal | Synchronous Python call returning `DreamStats` |
| **What it does** | Verify, dedupe, contradict-resolve, **mine new insights from transcripts** | Score 4 components, archive below threshold. No semantic work. No new insights. |
| **LLM role** | Drives the whole pipeline (Opus/Sonnet 4) | None. Pure Python math + SQL. |
| **Operator guidance** | Free-text `instructions` field (≤4096 chars) | Hard-coded weights + threshold args. No domain lens. |
| **Observability** | Stream pipeline events via session_id; structured errors | `DreamStats` summary; no streaming, no per-decision audit |
| **Reversibility** | Free — discard the output store, original untouched | None — archived rows stay archived; no `restore()` |
| **Cost model** | Per-token, async, runtime minutes-to-tens-of-minutes | ~50ms, zero token cost — but [archives 0 by default](DREAMING_FLOW.md#gap-a-entity-density-floor-default-archives-0-on-real-data) |
| **Cancellation** | First-class `cancel()` API on pending/running | Ctrl-C interrupts mid-call; no clean state |
| **Concurrency / safety** | Locks input store and sessions while dream is pending/running; rejects archive/delete of inputs | None; concurrent writes could race the dreaming pass |
| **Output review** | Operator inspects new store, decides attach vs discard | No review — mutation is committed before return |
| **Failure handling** | Discrete error types: `timeout`, `internal_error`, `input_*_unavailable`, etc. Output store persists with partial contents on failure. | Python exceptions; partial archive state if mid-pipeline failure |

**The key contrast: Claude treats dreaming as a transformation operation
that produces a reviewable artifact. memgc treats it as a side-effect on
shared state.** That asymmetry is the structural lesson.

---

## 3. The 8 patterns worth borrowing (ranked)

Each pattern is ranked by *value to memgc per unit of implementation effort*.
Rank 1 is the most impactful borrow; rank 8 is nice-to-have. The Recommended
column flags my call for what to land in the first redesign release.

| # | Pattern | What it gives us | Recommended? |
|---|---|---|---|
| 1 | **Read-only input, materialized new output** | Free rollback, A/B testing, no orphan rows, eliminates entire bug classes. Replaces `dry_run=True` with something strictly more useful. | **✅ Must-have** |
| 2 | **Sessions/transcripts as first-class input** | Re-extraction with newer prompts. Mines insights the old `extract()` missed. Catches contradictions backed by raw quotes. | **✅ Must-have** |
| 3 | **Free-form `instructions` parameter** | Per-deployment domain lens. Coding agent vs customer-support agent vs medical-records agent dream differently against the same DB. | **✅ Must-have** |
| 4 | **Structured lifecycle (pending → running → completed/failed/canceled)** | Operator-friendly state machine. Even in a synchronous library, the `Dream` return object can carry the terminal state explicitly. | **✅ Must-have** |
| 5 | **Stream pipeline events** | "Watch the bench think" applied to dreaming. Aligns with CLAUDE.md hard rule about verbose long-running ops. | **✅ Recommended** |
| 6 | **Discrete typed error states** | `timeout`, `input_too_large`, `storage_locked`, etc. Programmatic handling beats catching `Exception`. | **✅ Recommended** |
| 7 | **Cancel API for in-flight dreams** | Operator can abort a slow dream without orphaning state. Pairs with async/long-running variant. | ⚠️ V2 — requires async runner first |
| 8 | **List/archive dream records** | Operator can browse historical dreams and reason about decay over time. | ⚠️ V2 — needs a `dream` table in the schema |

### Pattern-by-pattern translation

#### Borrow 1 — Read-only input, materialized new output

**Claude:** the dream's input memory store is locked-read; the output is
a new memory store the operator chooses to attach.

**memgc translation:**

```python
# Today (mutates in place)
stats = mc.dreaming()

# After borrow (produces new DB)
dream = mc.dreaming(into="memory.dreamed.db", instructions="...")
# dream.output_path == Path("memory.dreamed.db")
# dream.stats.scanned, .archived, .kept, .new_insights
# Original mc.storage is untouched. Operator can:
#   - mc2 = MemGC.open(dream.output_path)  # promote
#   - Path(dream.output_path).unlink()      # discard
#   - keep both, diff them
```

What dies: `dry_run=True`. With a new output DB, the operator gets a *real*
result they can fully inspect — not a forecasted one. The "preview"
concept evaporates because the output IS the preview until promoted.

What stays: `mc.dreaming()` is still ONE method (CLAUDE.md "one method per
category" rule). The `into=` parameter is configurability around the
single primitive, like the existing `weights=` and `threshold=` args.

**Implementation cost:** medium. Storage layer needs a "copy to new path,
then apply mutations" mode. SQLite makes this trivial (`sqlite3 source
".backup target"`). The dreaming pipeline then operates on the COPY.

#### Borrow 2 — Sessions/transcripts as first-class input

**Claude:** `inputs=[{"type": "memory_store", ...}, {"type": "sessions",
"session_ids": [...]}]` — the dreaming pipeline sees both the memory store
and the raw transcripts.

**memgc translation:** the dreaming pipeline gains access to the
conversation messages that produced the memories. This requires a
schema addition because memgc doesn't currently retain transcripts past
`extract()`.

```python
# Schema addition
CREATE TABLE session (
    id TEXT PRIMARY KEY,
    started_at TEXT NOT NULL,
    speaker_a TEXT,
    speaker_b TEXT,
    extracted_at TEXT,
    archived_at TEXT
);
CREATE TABLE session_message (
    session_id TEXT NOT NULL REFERENCES session(id),
    idx INTEGER NOT NULL,
    speaker TEXT,
    date TEXT,
    text TEXT NOT NULL,
    PRIMARY KEY (session_id, idx)
);
CREATE TABLE memory_provenance (
    memory_id TEXT REFERENCES memory(id),
    session_id TEXT REFERENCES session(id),
    PRIMARY KEY (memory_id, session_id)
);
```

`mc.extract(messages, *, session_id=None)` would persist the conversation
under `session_id` (auto-generated if omitted) before producing memories,
and link every extracted `Memory` to its source session via
`memory_provenance`.

The dreaming pipeline then reads:
1. The `memory` table (existing)
2. The `session_message` rows joined via `memory_provenance` (new)
3. (Optional) operator-provided extra sessions not yet linked

What this unlocks:

- **Re-extraction with the latest prompts.** Older memories were
  extracted with v0.3 prompts that miss the joint-subject + quote-capture
  patterns added in Fix #16. Dreaming with the new prompt produces better
  facts from the same source material.
- **Contradiction detection backed by quotes.** "Memory says X, but the
  June 12 conversation says Y — Y wins, X archived, here's the source
  message."
- **New-insight mining.** The session covers a thread about Q4 deadlines
  that no single memory captured; dreaming produces a new summary memory.

**Implementation cost:** large. New tables, new indexes, `extract()`
signature change. But the storage impact is bounded — transcripts can be
chunked + compressed; old sessions can themselves be archived once their
memories are stable.

#### Borrow 3 — Free-form `instructions` parameter

**Claude:** `instructions="Focus on coding-style preferences; ignore
one-off debugging notes."` — up to 4096 chars, threaded into the
dreaming pipeline's prompts.

**memgc translation:** identical mechanic.

```python
dream = mc.dreaming(
    into="memory.dreamed.db",
    instructions="Focus on user's medical-history facts; ignore casual chit-chat.",
)
```

The Phase 3 LLM Judge prompt (see §5) interpolates `instructions` so the
domain lens shapes every cluster decision. Without instructions, the judge
uses generic discipline; with instructions, the operator narrows focus.

This is the **operator's domain plug-in.** Combined with the
CLAUDE.md "Prompts must stay GENERIC" rule for *packaged* prompts, this
gives memgc the best of both: the library ships generic, the operator
customizes per-deployment via a runtime parameter.

**Implementation cost:** trivial. New optional parameter, threaded into
one prompt's template variable.

#### Borrow 4 — Structured lifecycle on the return object

**Claude:** the `Dream` resource exposes `status: "pending" | "running" |
"completed" | "failed" | "canceled"`.

**memgc translation:** even synchronous, the return object carries the
terminal state explicitly. Replaces today's "throw exception on failure,
return `DreamStats` on success" with a richer model.

```python
@dataclass(frozen=True)
class Dream:
    """Return value of mc.dreaming()."""
    status: Literal["completed", "failed", "canceled"]
    output_path: Path | None       # None on failed before any output
    instructions: str | None
    stats: DreamStats              # existing fields
    error: DreamError | None       # populated on failed
    started_at: str                # ISO timestamp
    ended_at: str                  # ISO timestamp

    def __str__(self) -> str: ...
```

`DreamStats` remains the inner data; `Dream` wraps it with lifecycle.
`completed` is the normal path. `failed` means an exception was caught
mid-pipeline — partial output preserved if any. `canceled` is reserved for
the V2 async variant; sync calls never return `canceled`.

**Implementation cost:** small. New return type wrapping the existing one.

#### Borrow 5 — Stream pipeline events

**Claude:** the dream has `session_id`; subscribing to its events streams
what the pipeline is reading and writing in real time.

**memgc translation:** since dreaming is synchronous in a library, the
events stream out via a callback or stdout in real time. This aligns with
the CLAUDE.md hard rule: long-running ops must be verbose, with a
live-monitor command in every launch.

```python
def on_event(event: DreamEvent) -> None:
    print(f"[dream] {event.phase} ({event.elapsed_s:.1f}s): {event.summary}")

dream = mc.dreaming(into="...", verbose=True, on_event=on_event)
```

Per-phase events would be:

```
[dream] phase 1 score (0.04s): scanned=1002 → HOT=783 BORDER=189 COLD=30
[dream] phase 2 cluster (0.31s): 219 candidates → 14 clusters (avg size 15.6)
[dream] phase 3 judge (4.8s, n=14 parallel)
[dream]   cluster 1/14: MERGE → 4 archived, 1 canonical
[dream]   cluster 2/14: KEEP → 6 false positives spared
[dream]   ...
[dream] phase 4 summarize (1.2s): 2 large-archive clusters summarized
[dream] phase 5 commit (0.18s): 1 transaction, 73 archived, 8 canonical/summary inserts
```

**Implementation cost:** small. The pipeline emits events between phases;
the verbose-flag printer subscribes by default.

#### Borrow 6 — Discrete typed error states

**Claude:** non-exhaustive error types include `timeout`, `internal_error`,
`memory_store_org_limit_exceeded`, `input_memory_store_too_large`,
`input_memory_store_unavailable`, `input_session_unavailable`.

**memgc translation:** define a `DreamError` enum + dataclass.

```python
class DreamErrorType(StrEnum):
    TIMEOUT = "timeout"
    INTERNAL_ERROR = "internal_error"
    STORE_TOO_LARGE = "store_too_large"     # >N active rows (configurable)
    STORE_LOCKED = "store_locked"           # writer holds the DB
    SESSION_UNAVAILABLE = "session_unavailable"
    LLM_FAILED = "llm_failed"               # judge call malformed/timed out
    OUTPUT_PATH_BLOCKED = "output_path_blocked"  # destination already exists

@dataclass(frozen=True)
class DreamError:
    type: DreamErrorType
    message: str
    phase: int            # 1-5
    detail: dict[str, object] = field(default_factory=dict)
```

Operators handle programmatically:

```python
dream = mc.dreaming(into="...")
if dream.status == "failed":
    match dream.error.type:
        case DreamErrorType.LLM_FAILED:
            retry_later()
        case DreamErrorType.STORE_TOO_LARGE:
            chunk_and_retry()
```

**Implementation cost:** small. Standard error-type taxonomy.

#### Borrow 7 — Cancel API for in-flight dreams (V2)

**Claude:** `client.beta.dreams.cancel(dream.id)` flips a pending/running
dream to `canceled`.

**memgc translation (V2):** if we add an async variant later
(`mc.dreaming_async()` returning a handle), it'd support `.cancel()`. For
V1, Ctrl-C with proper signal handling in the LLM Judge step is the
fallback (any LLM call interrupted mid-flight is dropped; the
not-yet-applied output DB is left for the operator).

**Decision:** defer to V2. Async runner introduces complexity (background
threads, signal handlers) that doesn't pay for itself at v1.

#### Borrow 8 — List/archive dream records (V2)

**Claude:** `client.beta.dreams.list()` returns past dream records; archived
dreams are hidden by default but readable.

**memgc translation (V2):** a `dream_log` table that records every
`mc.dreaming()` call with timing, status, error, output_path. Operators
can query history:

```python
for d in mc.list_dreams(limit=20):
    print(d.started_at, d.status, d.stats.archived)
```

**Decision:** the `dream_log` table is needed anyway for §5 Phase 5 audit.
A `mc.list_dreams()` accessor is a small follow-up once the table exists.

---

## 4. The 4 patterns we should NOT borrow (with reasons)

| # | Pattern | Why it doesn't fit memgc |
|---|---|---|
| 1 | **"Dream" as a noun naming a resource type** | memgc already calls the verb `dreaming()`. Overloading "dream" to also mean "an asynchronous job resource" + "an output store" muddies the vocabulary. We keep `dreaming()` as the action and add a `Dream` return wrapper (Borrow 4). |
| 2 | **API service model (resource IDs, polling, async lifecycle)** | memgc is a library, not a hosted service. The operator's main loop is the Python process; we don't need to mint dream IDs, persist queue state, or expose REST. The sync path covers v1. |
| 3 | **Beta-header opt-in gating** | Library packaging via `uv add memgc`; no header layer. Maturity is signaled via SemVer (`0.4.0-rc.1`), not headers. |
| 4 | **Pinning to specific frontier models** | Claude Dreams only supports `opus-4-7` and `sonnet-4-6` during preview. memgc is BYO-LLM via `LlmClient` Protocol; the operator can plug Azure OpenAI, DeepSeek, Cerebras, local Ollama, or any future provider. Our judge prompt must be model-portable; theirs doesn't need to be. |

These four are **structural mismatches between an API and a library**.
Forcing them into memgc would import complexity without value.

---

## 5. Revised memgc architecture (Claude-inspired)

Folding Borrows 1-6 into the Part 3 sketch from
[DREAMING_FLOW.md](DREAMING_FLOW.md):

```
┌────────────────────────────────────────────────────────────────────┐
│                  mc.dreaming(into="new.db",                        │
│                              instructions="...",                   │
│                              sessions=[...])                       │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
┌────────────────────────────────────────────────────────────────────┐
│        PHASE 0.  COPY INPUT TO OUTPUT  (Borrow 1)                  │
│                                                                    │
│   - sqlite3 source.db ".backup new.db"                             │
│   - Verify backup integrity (PRAGMA quick_check)                   │
│   - All subsequent phases operate on new.db                        │
│   - Original mc.storage is untouched for the entire pipeline       │
│                                                                    │
│   Cost: 0 LLM, ~100ms on a 10K-row DB.                             │
│   Output: pipeline working DB at the operator's specified path.    │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
┌────────────────────────────────────────────────────────────────────┐
│   PHASE 1.  LOAD INPUTS (Borrow 2: sessions + memories)            │
│                                                                    │
│   Load:                                                            │
│    - All active memory rows from new.db                            │
│    - Linked session_message rows via memory_provenance JOIN        │
│    - Plus any operator-supplied extra sessions (sessions= arg)     │
│                                                                    │
│   Bounded: N active rows + M session-token-budget (~50K-200K tokens │
│   default). If inputs exceed budget → error STORE_TOO_LARGE,       │
│   operator chunks.                                                 │
│                                                                    │
│   Cost: 0 LLM, ~3 SQL JOINs, ~100-300ms.                           │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
┌────────────────────────────────────────────────────────────────────┐
│   PHASE 2.  SCORE + PRE-FILTER  (recalibrated from v0.4.0)         │
│                                                                    │
│   Apply the 4+1 component score (now with extract-time importance, │
│   see Gap F fix). Two thresholds:                                  │
│    - τ_keep = 0.30 → HOT (skip Phases 3-5 entirely)                │
│    - τ_cold = 0.10 → COLD (candidate for archive)                  │
│    - In between → BORDER (Phase 3 input)                           │
│                                                                    │
│   Cost: 0 LLM, ~50ms / 10K rows.                                   │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
┌────────────────────────────────────────────────────────────────────┐
│   PHASE 3.  CLUSTER  (entity overlap + embedding cosine)           │
│                                                                    │
│   Group BORDER ∪ COLD by:                                          │
│    - Shared entities (≥2 overlap)                                  │
│    - Embedding cosine ≥ 0.85                                       │
│   Apply coverage budget (top-M-per-entity protected from archive). │
│                                                                    │
│   Cost: 0 LLM, ~200-500ms.                                         │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
┌────────────────────────────────────────────────────────────────────┐
│   PHASE 4.  LLM JUDGE  (Borrow 3: instructions-aware)              │
│                                                                    │
│   For each cluster, ONE LLM call:                                  │
│    - Input: cluster memories + linked session quotes + instructions │
│    - Output JSON: { decision: KEEP | ARCHIVE | MERGE | PRUNE,      │
│                    canonical_memory?, survive_ids?, archive_ids? } │
│                                                                    │
│   K parallel calls. Instructions shape every decision uniformly.   │
│   Provenance-aware: the judge can quote the source session message │
│   in its reason field.                                             │
│                                                                    │
│   Cost: K LLM calls (parallel), ~3-8s wall time.                   │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
┌────────────────────────────────────────────────────────────────────┐
│   PHASE 5.  INSIGHT MINING  (Borrow 2's most ambitious payoff)     │
│                                                                    │
│   For each session in scope, one LLM call:                         │
│    - Input: session_messages + currently-active memories           │
│      derived from that session                                     │
│    - Output: new atomic facts the original extract() missed        │
│                                                                    │
│   Filter: drop new facts that semantically overlap with existing   │
│   active memories (cosine ≥ 0.85 against vec_memory).              │
│                                                                    │
│   This is what makes the pipeline "intelligent" — it surfaces      │
│   facts that weren't captured the first time.                      │
│                                                                    │
│   Cost: S LLM calls (S = session count), ~3-8s.                    │
│   Optional — skipped if sessions=[] (DB-only dream).               │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
┌────────────────────────────────────────────────────────────────────┐
│   PHASE 6.  COMMIT IN OUTPUT DB  (Borrow 1: input untouched)       │
│                                                                    │
│   All writes happen against new.db, never source.db. ONE           │
│   transaction in new.db:                                           │
│    1. Insert canonical/summary/insight memories                    │
│    2. UPDATE status='archived' for the doomed                      │
│    3. DELETE orphan memory_entity / entity_edge rows               │
│    4. Insert into dream_log with all decisions                     │
│                                                                    │
│   Cost: 0 LLM, ~4 SQL statements, single COMMIT.                   │
└─────────────────────────────┬──────────────────────────────────────┘
                              │
                              ▼
                       Dream (Borrow 4)
                       ├── status="completed"
                       ├── output_path=new.db
                       ├── stats: DreamStats
                       ├── error=None
                       ├── started_at, ended_at
                       └── on_event stream emitted Borrows 5+6 events
```

Differences vs Part 3 of [`DREAMING_FLOW.md`](DREAMING_FLOW.md):

1. **Phase 0** (Copy) added — the immutability borrow.
2. **Phase 1** (Load) now loads sessions, not just memories.
3. **Phase 5** (Insight Mining) is *new* — the Claude pattern of mining
   transcripts for facts the original extract missed.
4. **Phase 6** (Commit) writes only to the output DB; source DB is never
   mutated. No `dry_run` parameter needed.
5. **Return shape** is `Dream`, not `DreamStats`. `DreamStats` lives inside.

Total LLM calls per dream:
- **Phase 4 (Judge):** K parallel — typically 5-50
- **Phase 5 (Insight Mining):** S parallel — typically 0-20 (operator-controlled)
- **Others:** 0

**Floor: K LLM calls. No `extract()` cost change unless we wire Gap F's
importance signal at write-time (separate optional borrow).**

---

## 6. API surface — three candidates

How `dreaming()` looks to the operator after the borrows. Each candidate
respects "one method per category."

### Candidate A — Verb method + `Dream` return (RECOMMENDED)

```python
dream = mc.dreaming(
    into="memory.dreamed.db",         # output path; required
    instructions="...",               # operator's domain lens
    sessions=["sess_a", "sess_b"],    # optional extra sessions
    weights=ScoreWeights(...),        # existing
    threshold=0.10,                   # existing (renamed concept: τ_cold)
    half_life_days=90.0,              # existing
    timeout_s=600,                    # NEW — pipeline budget
    verbose=True,                     # streams events to stderr
)
if dream.status == "completed":
    promoted = MemGC.open(dream.output_path)
elif dream.status == "failed":
    print(dream.error.type, dream.error.message)
```

Pros: keeps the verb, configurability via kwargs, clean `Dream` wrapper.
Cons: `into=` is required — breaks the v0.4.0 signature.

### Candidate B — Two methods (dreaming + commit-or-discard)

```python
dream = mc.dreaming(instructions="...", sessions=[...])
# Output written to a tempfile; not yet promoted
mc.promote_dream(dream)   # or mc.discard_dream(dream)
```

Pros: cleaner workflow ("produce, then promote") matches Claude's mental model.
Cons: two extra public methods (`promote_dream`, `discard_dream`) violate
"one method per category" rule. Operator must always call promote-or-discard
to clean tempfiles. Implicit state.

### Candidate C — Keep in-place mutation as default, opt into copy mode

```python
# Default — same as today, mutates in place
stats = mc.dreaming()                 # legacy behavior

# Opt-in — Claude-style with into=
dream = mc.dreaming(into="memory.dreamed.db", instructions="...")
```

Pros: backwards-compat with v0.4.0.
Cons: two execution modes inside one method violates the spirit of "one
method, one pipeline" — operator has to read docs to know which behavior
they got. Per CLAUDE.md "sharpening trumps backwards-compat" we should
ship the clean break.

**Recommendation: Candidate A.** Major version bump (`0.4.0` → `1.0.0`),
single-line migration for callers, no implicit modes, no extra methods.

---

## 7. Schema additions required

Borrows 1, 2, and 6 together add these schema objects. All migration-safe
(additive, default values, no breaking column changes to existing tables).

```sql
-- Borrow 2: session retention
CREATE TABLE session (
    id              TEXT PRIMARY KEY,           -- UUID
    started_at      TEXT NOT NULL,              -- ISO8601 UTC
    speaker_a       TEXT,
    speaker_b       TEXT,
    extracted_at    TEXT,                       -- when extract() ran
    archived_at     TEXT                        -- when this session itself was archived
);

CREATE TABLE session_message (
    session_id      TEXT NOT NULL REFERENCES session(id),
    idx             INTEGER NOT NULL,
    speaker         TEXT,
    date            TEXT,
    text            TEXT NOT NULL,
    PRIMARY KEY (session_id, idx)
);

CREATE TABLE memory_provenance (
    memory_id       TEXT REFERENCES memory(id),
    session_id      TEXT REFERENCES session(id),
    message_idx     INTEGER,                    -- which message in the session
    PRIMARY KEY (memory_id, session_id, message_idx)
);

CREATE INDEX idx_session_message_session ON session_message(session_id);
CREATE INDEX idx_memory_provenance_memory ON memory_provenance(memory_id);
CREATE INDEX idx_memory_provenance_session ON memory_provenance(session_id);

-- Borrow 6 + 8: dream audit log
CREATE TABLE dream_log (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    dream_id        TEXT NOT NULL,              -- one UUID per dreaming() call
    source_db_path  TEXT NOT NULL,              -- input DB at the moment of dream
    output_db_path  TEXT NOT NULL,              -- target path
    instructions    TEXT,
    status          TEXT NOT NULL,              -- completed | failed | canceled
    error_type      TEXT,                       -- DreamErrorType (if failed)
    error_message   TEXT,
    scanned         INTEGER NOT NULL,
    archived        INTEGER NOT NULL,
    new_insights    INTEGER NOT NULL,
    elapsed_s       REAL NOT NULL,
    started_at      TEXT NOT NULL,
    ended_at        TEXT NOT NULL
);

CREATE TABLE dream_decision (
    dream_id        TEXT NOT NULL,
    cluster_id      INTEGER NOT NULL,
    decision        TEXT NOT NULL,              -- KEEP | ARCHIVE | MERGE | PRUNE
    reason          TEXT,
    archived_ids    TEXT,                       -- JSON array
    canonical_id    TEXT,                       -- for MERGE/SUMMARY
    PRIMARY KEY (dream_id, cluster_id)
);
```

The session table makes the library substantially heavier (transcripts
can be big), but it's the cost of being able to *mine new insights* —
the Claude-pattern's most powerful payoff. Compression-on-archive of old
sessions is a follow-up.

---

## 8. Compatibility, migration, version policy

This is a **breaking change to the dreaming() return type, signature, and
mutation model.** Per CLAUDE.md "sharpening trumps backwards-compat":

| What changes | v0.4.0 → after |
|---|---|
| Return type | `DreamStats` → `Dream` (DreamStats lives at `.stats`) |
| Mutation | in-place archive → produces new DB; original untouched |
| Required arg | none → `into=path` |
| `dry_run` | parameter | removed (output DB IS the preview) |
| `extract()` | optional `session_id` parameter added |
| Schema | `session`, `session_message`, `memory_provenance`, `dream_log`, `dream_decision` tables added (migration-safe additive) |
| Version bump | `0.4.x` → `1.0.0` |

Migration for existing callers:

```python
# Before (v0.4.0)
stats = mc.dreaming(threshold=0.075)
print(stats.archived)

# After (v1.0.0)
dream = mc.dreaming(into="memory.dreamed.db", threshold=0.075)
if dream.status == "completed":
    print(dream.stats.archived)
    # Promote when ready:
    mc2 = MemGC.open(dream.output_path)
```

A one-liner conversion. Documented in CHANGELOG with a sample diff.

DB schema migration: new tables are CREATE-IF-NOT-EXISTS in `MemGC.open()`.
Existing rows have no provenance; their first dreaming() pass treats them
as "DB-only" (no session input available, Phase 5 skipped for those
memories). New extracts populate provenance going forward.

---

## 9. Open questions the brainstorm still needs to settle

Carried over from [DREAMING_FLOW.md §Open Questions](DREAMING_FLOW.md#open-design-questions),
narrowed and updated for the Claude-inspired architecture:

1. **Required vs optional `into=`?**
   - Required (Candidate A): every dreaming() produces a new DB. No
     accidental mutation possible. Operator must clean up tempfiles.
   - Optional (Candidate C): default to in-place, opt-in to new-DB mode.
     Backwards-compat but two paths in one method.
   - **My recommendation:** required. Discipline > compat.

2. **Sessions: persist by default in `extract()`, or opt-in?**
   - Persist by default: storage cost ~5-10x without compression. Enables
     insight mining always-on.
   - Opt-in via `extract(messages, persist_session=True)`: lighter
     default; operators who want dreaming-with-insights flip the flag.
   - **My recommendation:** persist by default but offer
     `mc.dreaming(prune_old_sessions=True)` to clean up sessions older
     than N days after their memories stabilize.

3. **Insight mining: always-on or operator-triggered?**
   - Always-on: Phase 5 runs every dream, costs S LLM calls.
   - Operator-triggered: `mc.dreaming(mine_insights=True)` gates the phase.
   - **My recommendation:** always-on. The whole point of moving to the
     Claude pattern is the insight-mining payoff; gating it makes the
     library's "intelligent" claim weaker.

4. **Importance at extract() — wire it now or defer?**
   - Wire now (+1 LLM per extract): the Phase 2 score becomes much more
     informative; cold-but-critical rows protected.
   - Defer: Phase 4 judge can ask about importance when it sees the
     cluster.
   - **My recommendation:** defer. Phase 4 already inspects the same
     information; adding a separate extract-time call doubles LLM cost
     for marginal gain.

5. **Coverage budget M — fixed or adaptive?**
   - Fixed M=3 per entity: simple, predictable.
   - Adaptive based on entity frequency: rare entities get full
     protection, common entities (speaker, dates) get M=0.
   - **My recommendation:** adaptive — fixed M=3 wastes protection on
     speaker entity which is structural, not signal.

6. **Async/cancellable variant — V1 or V2?**
   - V1: ship sync + add `mc.dreaming_async()` returning a handle.
   - V2: sync-only V1, async in a follow-up release.
   - **My recommendation:** V2. Async runner is a category of complexity
     better isolated.

7. **`prune_old_sessions` policy — TTL or LRU?**
   - TTL: sessions older than N days deleted from `session_message`.
   - LRU: keep most-recent K sessions; archive oldest.
   - **My recommendation:** TTL with a default of 365 days. Predictable;
     calendar-based reasoning works.

8. **Postgres tier-2 — same architecture?**
   - The whole pipeline assumes SQLite `.backup` for Phase 0. Postgres
     would need `pg_dump | pg_restore` or a `CREATE DATABASE … TEMPLATE`
     pattern.
   - **My recommendation:** identical architecture, Storage Protocol
     gains a `clone_to(path)` method; SQLite implements via .backup,
     Postgres via template.

---

## Summary

The Claude Dreams pattern reshapes memgc's redesign in three structural
ways: input is read-only, transcripts join the dreaming inputs, and
operator-supplied instructions shape per-deployment behavior. Adopting
these three borrows — alongside the existing Part 3 sketch from
DREAMING_FLOW.md — produces a 6-phase pipeline that fixes all 7 gaps,
adds insight-mining as a new capability, costs K+S LLM calls per dream,
and ships behind a clean v1.0.0 API.

The next step in the brainstorm is to confirm the borrow scope (the 8
recommendations in §3) and the API candidate (§6), then write the design
spec.
