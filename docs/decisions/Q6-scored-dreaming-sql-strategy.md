# Q6 — How does `Storage::dreaming` compute the scored-dreaming formula in SQL?

**Status:** ✅ Locked 2026-05-04 — **Option B (fetch + score in Rust + batch DELETE)**
**Context:** [`docs/plans/M7-scored-dreaming-and-injection-safety.md`](../plans/M7-scored-dreaming-and-injection-safety.md) §M7b — "The decision that gates M7b"

---

## The question, in plain English

M7b replaces today's linear `importance -= 0.1` decay with a 6-component
weighted score borrowed from openclaw `short-term-promotion.ts:43-50`.
One of those components is **recency**:

```
recency = exp(-ln(2) · age_days / half_life_days)
```

That `exp` has to be evaluated *somewhere*. Today's dreaming runs three SQL
statements (UPDATE + DELETE + DELETE) inside a single transaction. The
decision is: do we keep score evaluation in SQL, or move it to Rust?

This decision is load-bearing for two reasons:

1. **Portability.** MemGC plans a Postgres adapter (M2 followup). Whatever
   strategy we pick must work in both adapters or we end up with two divergent
   dreaming implementations.
2. **Consistency.** The current dreaming wraps three statements in `BEGIN
   IMMEDIATE` so a concurrent `save()` cannot insert a low-importance row that
   phase 3 then deletes as collateral. M7a's reviewer flagged this as a real
   property worth preserving.

---

## Why SQLite's `EXP()` is unreliable

SQLite added math functions (`EXP`, `LOG`, `POW`, etc.) in **3.35.0**
(2021-03-12), and they live behind the build-time flag
`SQLITE_ENABLE_MATH_FUNCTIONS`.

This is not a runtime feature flag. It is determined when the SQLite C
library is **compiled**. Different platforms ship different builds:

| Platform | Default SQLite | Math functions? |
|---|---|---|
| macOS 14 / 15 | system 3.43+ | ✅ enabled |
| Ubuntu 22.04 LTS | apt 3.37 | ❌ flag off in package |
| Debian 12 | apt 3.40 | ❌ flag off in package |
| Alpine 3.19 (CI) | apk 3.44 | ✅ enabled |
| Windows MSYS2 | mingw 3.45 | ✅ enabled |

`sqlx` 0.8 does **not** bundle SQLite by default. We use the system library
(`default-features = false` in our `Cargo.toml`). Even if we enabled the
`sqlite-bundled` cargo feature, that swaps in `libsqlite3-sys` — whose math
support depends on whether the bundled binary was compiled with the flag.

**Conclusion:** any SQL using `EXP()` will silently fail on a measurable
fraction of users' machines. Not acceptable for a library shipped via
`cargo add` / `uv add`.

---

## The three options

### Option A — `sqlx` math feature

Enable a hypothetical `sqlx` feature that pulls in math support.

**Verdict: not viable.** sqlx 0.8 has no such feature. The `sqlite-bundled`
feature swaps the binary, which still depends on compile-time flags. Even
if it worked for SQLite it would not give us Postgres parity (Postgres has
`exp()` natively, but the abstraction layer would still differ).

### Option B — Fetch + score in Rust + batch `DELETE`

Read all in-scope rows, run `Memory::score(now, &config)` per row, collect
the IDs whose score falls at or below `survival_threshold`, then issue
`DELETE WHERE id IN (?, ?, ...)`.

**Pros:**
- Same Rust code path for both adapters. The score function lives in
  `memory.rs` and both adapters share it.
- `f64::exp` is exact and zero-dependency.
- The scoring math evolves freely without touching SQL.
- Rust-side scoring gives us inspectable per-row score components for free
  (useful for "why was this row collected?" debugging).

**Cons:**
- Loses the single-SQL-statement atomicity of today's three-DELETE design.
- All in-scope rows are pulled into memory.

**Mitigations:**
- Wrap fetch + delete in `BEGIN IMMEDIATE` (`pool.begin().await?` in
  sqlx) so the transaction sees a consistent snapshot, and concurrent
  writers are serialized against the dreaming. This restores the same
  consistency property the M7a reviewer flagged.
- Memory cost is bounded by `per-scope row count` × ~250 bytes. For an
  agent with 100k memory rows in one scope, that's ~25 MB — uncomfortable
  but not catastrophic. Dream is an infrequent operation; users with
  larger fleets can dreaming per-scope.

### Option C — Piecewise SQL approximation

Approximate `exp(-x)` with a piecewise-linear or polynomial function in
pure SQL using `CASE WHEN`.

**Verdict: rejected.** Real implementations of this are ugly (10+ branches
to keep error under 1%), the approximation parameters need empirical
tuning, and the SQL becomes opaque to anyone not already familiar with
the trick. Even if the math worked, the maintenance cost is
disproportionate to the consistency property it preserves.

---

## Decision: **Option B**

**The portability + flexibility benefit outweighs the in-memory cost.**
Bullet-by-bullet:

- **Portability beats elegance.** Option A would have been one line if it
  existed; it doesn't. Option C is technically pure-SQL but its complexity
  makes it harder to reason about than Option B.
- **`BEGIN IMMEDIATE` recovers the consistency property.** The reviewer's
  M7a concern was about a low-importance row being inserted between phases
  and deleted as collateral. With the entire dreaming (fetch + score + delete)
  inside one transaction, that concurrent insert is serialized — same
  observable behavior as today.
- **Rust scoring is observable.** When we eventually add a `gc.dry_run()`
  or `gc.explain(memory_id)` API, the score-in-Rust design exposes the
  components by construction.
- **The memory bound is OK for the design's target.** MemGC's pitch is
  for autonomous agents with bounded scope sizes (one user, one task).
  100k+ rows in a single scope is an edge case, and even there 25 MB is
  not a hard ceiling.

---

## Implementation contract

When M7b lands, both `InMemoryStorage::dreaming` and `SqliteStorage::dreaming`
follow this shape:

```rust
async fn dreaming(&self, config: &DreamConfig) -> Result<DreamStats> {
    // 1. Open a transaction.
    let mut tx = self.pool.begin().await?;

    // 2. Fetch all rows in every scope (or per-scope if scope filtering
    //    is added later) under transaction snapshot.
    let rows = sqlx::query_as!(...).fetch_all(&mut *tx).await?;

    // 3. Score each row in Rust, partition into survivors + collected.
    let now = Utc::now();
    let to_delete: Vec<Uuid> = rows
        .iter()
        .filter(|m| m.score(now, config) <= config.survival_threshold)
        .map(|m| m.id)
        .collect();

    // 4. TTL is independent of score — collect TTL-expired rows the same way.
    //    (Or handle TTL in the same fetch + filter pass.)

    // 5. Single DELETE WHERE id IN (...) — bind all UUIDs.
    //    Or chunked DELETE for large in_clauses (SQLite limit ~999 args).

    // 6. Commit.
    tx.commit().await?;
}
```

The `InMemoryStorage` adapter holds a `Mutex` for the same atomicity
guarantee; the existing M7a dreaming already uses this pattern.

---

## Reversibility

This decision is reversible. If a future SQLite version makes
`SQLITE_ENABLE_MATH_FUNCTIONS` a default, or if sqlx ships a portable
math abstraction, we can move the score computation back into SQL by
rewriting `Memory::score` as a pure SQL expression — the trait surface
(`DreamConfig` in, `DreamStats` out) does not change.

The 6-component formula and weights are independently revisable too;
they are constants in `ScoreWeights::default()` and a caller can
override them per-call. We are locking the *strategy* here, not the
*coefficients*.

---

## What this does not decide

- The actual coefficient values (locked at openclaw's defaults — see
  `MAX_QUERY_HASHES` / `MAX_RECALL_DAYS` decision in M7a Phase 1).
- The `survival_threshold` default — to be locked in M7b implementation.
- Whether dreaming should be scope-restricted (today it scans everything;
  per-scope is a future API addition if memory pressure becomes real).
- The deprecation policy for the old `decay_amount` / `decay_after` /
  `gc_threshold` fields — handled in M7b's PR description.
