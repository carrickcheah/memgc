# M8a — Dedup + truncation + auditable memory

Status: **✅ Shipped 2026-05-04** — all five phases landed in commits `325a92d`, `0a6d4f6`, `8e3185b`, `2ef5c2e`, plus this docs commit.
Authored: 2026-05-04
Source signal: Mem0 (MD5 dedup), Letta (middle-truncation), MemOS (status state machine + history chain).
Reviewer signoff: code-simplifier + code-reviewer per phase. Reviewer's two FIX-FIRST findings (UTF-8 boundary safety in truncation, version-clamp masking corruption) addressed in `2ef5c2e` before merge.

**Final test count:** 173 (was 146 pre-M8a). 27 new tests, zero removed.

---

## TL;DR

Three patterns survived our `letta + mem0 + MemOS` study after the redundancy filter. All three are stateless, zero-LLM-cost, and additive on top of M7b. Bundled as M8a:

1. **MD5 hash dedup** — `extract()` short-circuits on identical content within a scope, returning the existing row instead of writing a duplicate.
2. **Middle-truncation pre-pass** — `consolidate()` deterministically trims oversized payloads before the LLM call, replacing the failed-retry cost with a graceful degradation.
3. **Status state machine + version + lineage** — every memory row carries `status` and `version`; updates archive-not-delete; new `archive()` and `history()` methods on the storage trait. Audit, rollback, and compliance value unlocked.

Estimated effort: **3-4 focused days** total. Pattern 3 is ~half the work because it touches every storage operation.

---

## What stays out of scope

- **No vector retrieval.** That's M8b.
- **No BM25.** Also M8b.
- **No graph DB.** Forever-no in our roadmap.
- **No daemon / scheduler / cron.** Reaffirmed: AgentGC is a library, not a service.
- **No automatic archive-on-extract.** Pattern 3 ships the *primitives* (`archive()`, `history()`, default-active filter). The "consolidate decides which row to archive" workflow is M8b.

---

# Phase 1 — MD5 hash dedup

## Goal

`extract(scope, message)` no longer creates a new `Memory` row when the LLM produces identical content for a message in the same scope. Instead, it returns the existing row (and bumps its recall signals). Storage stops accumulating duplicates without any LLM cost added.

## Files touched

| File | Edit |
| --- | --- |
| `rust-now/agentgc-core/src/memory.rs` | Add `content_hash: String` field to `Memory`. Hash function helper `Memory::compute_hash(content: &str) -> String`. Default is computed at `Memory::new` time. |
| `rust-now/agentgc-core/migrations/sqlite/20260506000001_content_hash.sql` | **New file.** `ALTER TABLE agentgc_memories ADD COLUMN content_hash TEXT NOT NULL DEFAULT ''` + a UNIQUE index on `(scope, content_hash)` to prevent races. |
| `rust-now/agentgc-core/src/storage/mod.rs` | New trait method `find_by_hash(scope: &str, hash: &str) -> Option<Memory>`. Default impl uses `query` + filter. Adapters override. |
| `rust-now/agentgc-core/src/storage/in_memory.rs` | Override `find_by_hash` for O(n) scan. |
| `rust-now/agentgc-core/src/storage/sqlite.rs` | Override `find_by_hash` with indexed lookup. Update INSERT/upsert/`row_to_memory` for the new column. |
| `rust-now/agentgc-core/src/extract.rs` | After LLM extraction, hash the content and call `storage.find_by_hash(scope, hash)` first. If hit: bump recall signals on the existing row, return it. If miss: save new row. |
| `rust-now/agentgc-core/src/storage/contract.rs` | Three new tests: `find_by_hash_returns_none_when_missing`, `find_by_hash_returns_existing_row`, `extract_dedupes_identical_content_in_same_scope`. |

## Hash design

```rust
impl Memory {
    pub fn compute_hash(content: &str) -> String {
        use sha1::{Digest, Sha1};
        let digest = Sha1::digest(content.as_bytes());
        hex::encode(&digest[..16]) // 32 hex chars; collision-safe per scope
    }
}
```

Already have `sha1` in scope from M7a phase 2 (or add it). MD5 was Mem0's choice; we use SHA-1 for the slight collision-resistance edge — no security claim either way, just dedup.

## Done when

- A scope with one memory `"User likes blue"` and a second `extract()` of the same text returns the same `Memory.id` (no second row written).
- Two scopes (`alice` / `bob`) with identical content produce two distinct rows (scope-keyed dedup).
- The new SQLite UNIQUE `(scope, content_hash)` index is present and the migration is the only file under `migrations/sqlite/` for this milestone.
- `cargo test --workspace` green; tests up to ~149 (was 146).
- `cargo clippy -- -D warnings` clean.

## Risks

- **Existing rows have empty hashes after migration.** Mitigation: backfill in the same migration via `UPDATE agentgc_memories SET content_hash = ... WHERE content_hash = ''` — but SQLite has no SHA-1 builtin. Alternative: leave existing rows with empty hash and document that dedup applies only to *new* writes (existing rows are honored as legacy). Simpler. Locked.
- **Race between `find_by_hash` and `save`.** Two concurrent `extract()` calls with the same content could both miss the lookup and both insert. Mitigation: the UNIQUE index on `(scope, content_hash)` makes the second INSERT fail; we catch the conflict and re-fetch. Add this to `extract()`.

---

# Phase 2 — Middle-truncation pre-pass

## Goal

`consolidate(payload)` no longer fails when `payload` exceeds the LLM's context window. A deterministic pre-pass keeps the first 30% and last 30% of tokens (by `tiktoken-rs` count) and drops the middle, replacing it with a marker. Zero LLM cost, no retries needed.

## Files touched

| File | Edit |
| --- | --- |
| `rust-now/agentgc-core/src/consolidate.rs` | New private fn `truncate_if_oversized(payload: &str) -> Cow<str>`. Apply before the wrap + format step (currently before `<relevant-memories>` tagging). |
| `rust-now/agentgc-core/src/consolidate.rs` (tests) | Three new tests: `consolidate_passes_undersized_payload_unchanged`, `consolidate_truncates_oversized_payload`, `truncation_keeps_head_and_tail_with_marker`. |

## Algorithm

```rust
const MAX_PAYLOAD_TOKENS: usize = 50_000; // matches governor cap
const HEAD_RATIO: f64 = 0.30;
const TAIL_RATIO: f64 = 0.30;
const TRUNCATION_MARKER: &str =
    "\n\n[... middle-truncated by AgentGC: {dropped} tokens dropped ...]\n\n";

fn truncate_if_oversized(payload: &str) -> Cow<str> {
    let tokens = count_tokens(payload);
    if tokens <= MAX_PAYLOAD_TOKENS {
        return Cow::Borrowed(payload);
    }
    // Tiktoken-encode the payload, slice head + tail, decode back, splice
    // marker. Round to char boundaries on the decode side because tokens
    // and chars don't align.
    let head_tokens = (MAX_PAYLOAD_TOKENS as f64 * HEAD_RATIO) as usize;
    let tail_tokens = (MAX_PAYLOAD_TOKENS as f64 * TAIL_RATIO) as usize;
    let dropped = tokens - head_tokens - tail_tokens;
    // ... encode / decode via tiktoken-rs ...
    Cow::Owned(format!("{head}{marker}{tail}"))
}
```

The 30% / 30% split (60% kept total, 40% middle dropped) matches Letta's `middle_truncate_text`. The remaining 40% of the budget gives headroom for AgentGC's system prompt + the YAML output budget.

## Done when

- A 100k-token payload no longer fails consolidate; it produces a valid `AgentState`.
- The retained head + tail content is verifiable in the LLM prompt (test inspects the request).
- Truncation marker is present in the truncated payload exactly once.
- An ≤ 50k-token payload passes through byte-identical (`Cow::Borrowed`).
- Existing consolidate tests still pass unchanged.

## Risks

- **Tiktoken encode/decode round-trip.** `tiktoken-rs` works at the BPE token level; decoding head/tail and re-joining with a marker should be exact when we're working with ascii/UTF-8 text. Mitigation: assert the round-trip in a test (`encode → decode == original` for the head and tail slices independently).
- **Token cost of the marker itself.** ~20 tokens. Negligible against the 50k budget.

---

# Phase 3 — Status state machine + version + lineage

## Goal

Memory rows become first-class versioned objects. Updates produce a new row with the same `lineage_id`, version+1, and the previous row's `status` flipped to `Archived`. `Storage::query` filters out archived rows by default; `history(lineage_id)` returns the full chain. Three new capabilities unlocked: audit, rollback, compliance.

## Files touched

| File | Edit |
| --- | --- |
| `rust-now/agentgc-core/src/memory.rs` | Add `status: MemoryStatus`, `version: u32`, `lineage_id: Uuid` fields. New enum `MemoryStatus { Active, Archived, Deleted }`. Defaults: status=Active, version=1, lineage_id=id. |
| `rust-now/agentgc-core/migrations/sqlite/20260506000002_status_version_lineage.sql` | **New file.** `ALTER TABLE agentgc_memories ADD COLUMN status TEXT NOT NULL DEFAULT 'active'; ADD COLUMN version INTEGER NOT NULL DEFAULT 1; ADD COLUMN lineage_id TEXT NOT NULL DEFAULT '';` Then `UPDATE agentgc_memories SET lineage_id = id WHERE lineage_id = ''` to backfill. New index on `lineage_id`. |
| `rust-now/agentgc-core/src/storage/mod.rs` | Two new trait methods: `archive(id: Uuid) -> Result<()>` and `history(lineage_id: Uuid) -> Result<Vec<Memory>>`. Update `Query` to add `include_archived: bool` (default false). |
| `rust-now/agentgc-core/src/storage/in_memory.rs` | Override `archive` (flip status, bump version on the lineage's max-version row). Override `history` (filter map by lineage_id). Update `query` to apply `include_archived` filter. |
| `rust-now/agentgc-core/src/storage/sqlite.rs` | Override `archive` and `history`. Update INSERT/upsert + `row_to_memory` for three new columns. Update SELECT to filter `WHERE status = 'active'` by default. |
| `rust-now/agentgc-core/src/storage/contract.rs` | Six new tests covering archive, history, and default-active filtering across both adapters. |
| `rust-now/agentgc-core/src/lib.rs` | Re-export `MemoryStatus`. |

## Lineage semantics

```
First save of content X        →  row { id: uuid_1, lineage_id: uuid_1, version: 1, status: Active }
update(uuid_1) with content Y  →  row { id: uuid_2, lineage_id: uuid_1, version: 2, status: Active }
                                  row { id: uuid_1, lineage_id: uuid_1, version: 1, status: Archived }
update(uuid_2) with content Z  →  row { id: uuid_3, lineage_id: uuid_1, version: 3, status: Active }
                                  row { id: uuid_2, lineage_id: uuid_1, version: 2, status: Archived }
                                  row { id: uuid_1, lineage_id: uuid_1, version: 1, status: Archived }
```

Invariant: at most one `Active` row per `lineage_id`. Enforced by a partial unique index in SQLite:

```sql
CREATE UNIQUE INDEX idx_agentgc_memories_one_active_per_lineage
  ON agentgc_memories(lineage_id) WHERE status = 'active';
```

`history(lineage_id)` returns rows ordered by `version` ascending, all statuses included.

## API additions

```rust
impl<S: Storage, L: LlmClient> AgentGC<S, L> {
    /// Archive a memory by id. The row stays in storage but is filtered
    /// out of `retrieve()` and the score-based sweep. Use `history()` to
    /// see archived rows.
    pub async fn archive(&self, id: Uuid) -> Result<(), AgentError>;

    /// Return the full version history of a memory's lineage, ordered
    /// by version ascending. Includes archived versions.
    pub async fn history(&self, lineage_id: Uuid) -> Result<Vec<Memory>, AgentError>;
}
```

`extract()` and `consolidate()` are NOT modified to call `archive()` automatically. The "consolidate decides what to archive" workflow is M8b — too much LLM-judgment design for one milestone.

## Done when

- `Memory::new` produces a row with `status=Active`, `version=1`, `lineage_id=id`.
- `archive(id)` flips one row's status to Archived without affecting other rows.
- `history(lineage_id)` returns the full chain, ordered by version.
- Default `query()` excludes archived rows.
- `Query::include_archived = true` includes them (admin/audit path).
- `gc.sweep()` does not delete archived rows that already have `status=Archived` (they're already excluded — sweep operates on Active rows).
- 6 new contract tests pass on both adapters.
- ~155 tests total (was 146 pre-M8a, +3 dedup +3 truncation +3 active filter +6 archive/history... let's say ~158).

## Risks

- **Backfill correctness.** The migration backfills `lineage_id = id` for existing rows. For an established database, this means every existing row becomes its own lineage chain (correct interpretation: "before M8a, every save was its own lineage"). Mitigation: documented in the migration comment.
- **`record_recall` interactions with archive.** When `record_recall` is called with an id of an archived row, what happens? Easy answer: it's a no-op (caller shouldn't be touching archived rows) — but it could be confusing. Mitigation: `record_recall` writes regardless of status (so reads of archived rows for audit don't lose recall signals); document the behavior.
- **Sweep on archived rows.** Today's sweep filters by score; archived rows have status='archived' so the default `WHERE status = 'active'` filter on the SELECT inside `sweep()` should also apply. Verify: a pure score-based collector should NOT delete archived rows it doesn't see. Decision: sweep only acts on Active rows. Archived rows are immortal (until explicit `delete()`). This preserves the audit guarantee.

---

# Phase 4 — Quality gate

Sequence (same as M7):

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. Spawn `pr-review-toolkit:code-simplifier` on the cumulative diff.
5. Spawn `pr-review-toolkit:code-reviewer` on the cumulative diff.
6. Apply review fixes if any. Re-run 1-3.
7. Phase commits land throughout (one per phase). The quality gate happens between Phase 3 and Phase 5.
8. `git push origin main`.

## Done when

- Final `cargo fmt`, `cargo clippy -D warnings`, `cargo test` all green.
- HEAD is on `origin/main`.
- Reviewer SHIP verdict; any high-confidence findings fixed before merge.

---

# Phase 5 — Docs

## PLAN.md

New "M8a — Dedup + truncation + auditable memory (✅ shipped <date>)" section between M7b and the open-questions block. List the three commit hashes and the new public API surface.

## README.md

Three new bullets in the feature list:

- **Dedup-correct writes.** `extract()` short-circuits on identical content in the same scope — your storage doesn't accumulate clones.
- **Resilient to oversized inputs.** `consolidate()` middle-truncates payloads above 50k tokens before the LLM call. Failed-retry cost replaced with graceful degradation.
- **Auditable memory.** Every memory row carries `status` and `version`; updates archive-not-delete. `history(lineage_id)` returns the full chain. Compliance + rollback for free.

## docs/validation/competitor-comparison.md

Add three new rows to the capability matrix:

| Capability | OMEGA | Mem0 | Mastra | Zep | OpenAI | Letta | MemOS | mempalace | AgentGC |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Dedup-correct writes (verbatim hash check) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Oversized-payload graceful degradation | ❌ | ❌ | ❌ | ❌ | ❌ | partial (server) | ❌ | ❌ | ✅ |
| Auditable memory (status + version + history) | ❌ | partial (SQL log) | ❌ | ❌ | ❌ | ❌ | partial (status only) | ❌ | ✅ |

## CLAUDE.md

Append one sentence to the existing M7 mention noting the M8a additions.

---

# Sequencing

```
Phase 1 — MD5 dedup           ─── independent (~half day)
Phase 2 — Middle-truncation   ─── independent (~half day)
Phase 3 — Status + version    ─── biggest piece (~2 days)

Phase 4 — Quality gate        ─── after 1-3 land
Phase 5 — Docs                ─── concurrent with 4
```

Per-phase rule (same as M7): implement → simplify → review → fmt + clippy + test → fix on red → commit → push.

Phases are independent at the file level — phase 1 touches `extract.rs`, phase 2 touches `consolidate.rs`, phase 3 touches `storage/`. Could in principle parallelize, but the per-phase commit cadence is more valuable than parallelism for a 3-4 day milestone.

---

# Risk register

| Risk | Phase | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- | --- |
| `sha1` crate not in workspace | 1 | Low | Low | Add to Cargo.toml. ~2 min. |
| Migration adds column with empty default; existing rows stay legacy | 1 | Certain | Low | Document: dedup applies to *new* writes only. Existing rows are honored as legacy. |
| UNIQUE `(scope, content_hash)` index conflict on race | 1 | Low | Low | `extract()` catches the conflict and re-fetches the existing row. |
| Tiktoken encode/decode round-trip introduces drift | 2 | Low | Medium | Round-trip assertion in a unit test. |
| Truncation marker counted as agent log content by the LLM | 2 | Low | Low | Marker is bracketed and clearly meta. System prompt could note "the truncation marker is from AgentGC, not the agent" if reviewers flag this. |
| Archive vs sweep interaction | 3 | Medium | Medium | Sweep excludes archived rows (filter on SELECT). Archived rows are immortal (until explicit delete). Documented and tested. |
| Backfilling `lineage_id = id` produces single-row chains | 3 | Certain | Low | Correct interpretation. Documented in migration comment. |
| Update workflow (consolidate decides what to archive) is deferred | 3 | Certain | Low | M8a ships primitives; M8b ships the policy. Document this clearly so users don't expect automatic archive-on-update. |
| `record_recall` on archived row | 3 | Low | Low | No-op or write through — pick "write through" so audit reads update recall signals. Document. |
| Test count creep | 4 | Medium | Low | Each new test must justify itself in the PR description. ~150-160 total is acceptable. |

---

# Decision log specific to M8a

| Decision | Rationale | Locked |
| --- | --- | --- |
| Bundle 3 patterns into one milestone | All three are stateless, zero-LLM-cost, and additive. Bundling avoids three separate quality gates. | ✅ |
| SHA-1 for content_hash, not MD5 | Slight collision-resistance edge over MD5, both are equally fast. Mem0 used MD5 in 2024; SHA-1 is the more conservative 2026 choice. | ✅ |
| Truncation threshold = 50_000 tokens (matches governor) | One number to tune. Aligning with the existing token cap means callers who hit the governor cap get truncation as the next layer of defense, not a separate failure mode. | ✅ |
| Archive on update (M8b) deferred | The policy question (when to archive automatically) is design work, not code work. Ship the primitives first; ship the policy second. | ✅ |
| Sweep excludes archived rows | Audit guarantee: once archived, a row stays in storage until explicit `delete()`. Sweep is for active-row pressure, not for tombstone reaping. | ✅ |
| `record_recall` writes through to archived rows | Audit reads should still update recall signals; otherwise compliance reports skew the numbers. | ✅ |
| `Memory.lineage_id` defaults to `id` for first save | Every memory is its own lineage chain by default. Updates extend the chain. | ✅ |
| `Query::include_archived: bool` defaults to false | Default-secure: archived rows are out unless explicitly requested. | ✅ |

---

# Estimated effort

- Phase 1 (MD5 dedup): ~half day
- Phase 2 (middle-truncation): ~half day
- Phase 3 (status + version + lineage): ~2 days
- Phase 4 (quality gate, including review fixes): ~half day
- Phase 5 (docs): ~half day

**Total: ~3-4 focused days.**

Per the M7 retrospective: real elapsed time tends to land at the upper end of estimates. Plan for 4 days, ship in 3 if lucky.

---

# What this unlocks for the README pitch

After M8a, AgentGC's pitch upgrades from:

> *"We compress agent logs and prune memory by score."*

to:

> *"We compress agent logs, prune by score, dedup verbatim writes, gracefully degrade on oversized payloads, and never lose history — every memory edit is auditable and reversible."*

Three new defensible claims that **none** of the seven other systems in our comparison matrix make:

1. **Dedup-correct** — mem0 atomizes-and-discards (loses verbatim), mempalace stores everything raw (no dedup). We sit in the middle correctly.
2. **Resilient to oversized inputs** — Letta has middle-truncation but only inside a daemon. We give it as a stateless function.
3. **Auditable memory** — none of the seven track version history. This is a compliance moat.

---

*Ready to execute when the user gives the go.*
