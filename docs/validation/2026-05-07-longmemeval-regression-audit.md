# LongMemEval R@5 regression audit (2026-05-07)

Companion to the retraction notice in
[`2026-05-05-longmemeval-held-out.md`](2026-05-05-longmemeval-held-out.md).
The published `R@5 = 0.984` and the user's re-measurement of `R@5 ≈ 0.20`
are ~5× apart. This doc is a **code-only** audit; nothing here is
re-measured. Suspects are ranked by how much of the gap each could
plausibly explain. Run the eval with the operator notes at the bottom
to confirm or eliminate each.

## Methodology summary

The held-out doc claimed the headline was reproducible from a single
`RetrieveConfig` `{ vector_weight: 0.7, bm25_weight: 0.3,
candidate_multiplier: 3 }`. The current pipeline runs more than that:
sanitize → intent classify → tune-for-intent → embed → search ×2 →
RRF merge → question-signal boosts → profile inject → touch. The doc
captures step "RRF merge weights"; every other step is invisible to
the user passing CLI flags. The single biggest finding of this audit
is **the doc never described the actual retrieval pipeline**, and at
least three of the steps it omits change ranking on LongMemEval-style
inputs by amounts large enough to matter.

---

## Suspect 1 — `tune_for_intent` silently overrides caller weights (HIGH)

**Where:** `rust-now/memgc/src/retrieve/mod.rs:239-247`,
called at line 296.

**What it does:** Classifies the query via regex (`retrieve/intent.rs`).
If `Temporal`, replaces `rrf_weight` with `0.9` and `cosine_weight`
with `0.1`, and bumps `candidate_multiplier` to ≥5 — regardless of
what the caller passed.

**Why this could explain a chunk of the regression:**

- LongMemEval's question categories include `temporal-reasoning`
  (124 / 450 = 27.6%). Most of those questions match
  `\bwhen\b` or relative-time phrases (the temporal regex set in
  `intent.rs:45-66`).
- For every Temporal question the user "locked" `0.7 / 0.3`, the
  pipeline silently ran with `0.9 / 0.1`. The cosine signal — the
  thing the doc says was worth +6 points — is effectively turned off
  for ~28% of held-out questions.
- Even if non-Temporal R@5 stayed at ~0.97, dropping Temporal R@5
  to ~0.0 would pull the overall to ≈ 0.72. Doesn't account for the
  full 0.984 → 0.20 gap, but accounts for >20 points of it.

**Test cheaply:** rerun with intent off (the code has no env switch;
the cheapest patch is to short-circuit `tune_for_intent` to
`base.clone()` and re-measure dev-50 — ~6 min, ~$0.10).

---

## Suspect 2 — `apply_question_signal_boosts` (HIGH)

**Where:** `rust-now/memgc/src/retrieve/mod.rs:763-822`, called at
line 323 between fusion and limit-trim.

**What it does:** Multiplicative score boost on top-`limit*2`
candidates: `+0.20 × proper-noun overlap`, `×1.40` for any
quoted-phrase match, `+0.10 × min(keyword overlap, 5)`. Resorts.

**Why this could explain another chunk:**

- Borrowed from mempalace's hybrid_v4 — they measured +5 to +8 points
  on **LoCoMo**. LongMemEval and LoCoMo have different statistics;
  LME questions name many entities that recur across haystack
  sessions (the user's friends, places, recurring topics).
- The boost uses **multiplicative** reordering. A correct session
  ranked #1 by RRF+cosine can be displaced by a non-answer session
  with more shared proper nouns. The boost factor for 3 shared names
  is `1.6×`; for 5 names + a keyword overlap of 5 it's `1.6 × 1.5 ≈
  2.4×`. That's enough to bury a rank-1 cosine hit.
- Boosts run on the merged pool **before** the trim, so they reorder
  the top-100. With LongMemEval haystacks of ~50 sessions, that's the
  whole corpus — boost ordering wins outright.

**Test cheaply:** short-circuit `apply_question_signal_boosts` to
return `candidates` unchanged; re-measure dev-50.

---

## Suspect 3 — Doc never described the run that produced 0.984 (MEDIUM)

**Where:** `docs/validation/2026-05-05-longmemeval-held-out.md` (now
retracted).

**What it claims:**
```
RetrieveConfig {
    limit: 10,
    vector_weight: 0.7,
    bm25_weight: 0.3,
    candidate_multiplier: 3,
}
```

**Why this is a problem regardless of the bug hunt:**

- `vector_weight` / `bm25_weight` were never field names of the
  current `RetrieveConfig` (today: `rrf_k`, `rrf_weight`,
  `cosine_weight`, `candidate_multiplier`, `include_profile`, `limit`).
  Either (a) the doc was authored against an earlier
  `RetrieveConfig` whose fusion was a literal weighted sum — in which
  case the 0.984 measurement isn't comparable to today's pipeline at
  all, or (b) the doc was never produced from a real run.
- `include_profile` is missing. With its default `true`, every query
  fetches the profile from a reserved scope. The harness never
  *writes* a profile, so this is a no-op today — but if the run was
  done in a context where a profile was set, the headline would be a
  rank-1 freebie from the profile row.
- No mention of intent classification or signal boosts. Both change
  ranking; both were "live" by the doc's own reproduction recipe.

**Test cheaply:** can't. The 0.984 measurement is unrecoverable; the
audit-trail body in the held-out doc is a record of what was
*claimed*, not a check we can re-run.

---

## Suspect 4 — `sanitize_query` over-aggressive on long questions (LOW)

**Where:** `rust-now/memgc/src/retrieve/mod.rs:78-130` (and the
200-char threshold at line 40).

**What it does:** Queries above 200 chars get truncated to the
trailing question / sentence. Passed-through verbatim below 200.

**Why probably not the issue:** LongMemEval-S questions are mostly
under 100 chars. Inspection of a sample (`docs/validation/...`-style
questions) shows averaged length ~50-80 chars. The sanitizer is a
no-op for ~all LME inputs. **Ruled out unless the harness
synthesises a longer query than `entry.question` upstream — it
doesn't (`examples/longmemeval.rs:283` passes `&entry.question`
directly).**

---

## Suspect 5 — Embedder dimension / batching edge cases (LOW)

**Where:** `examples/longmemeval.rs:248-266`.

- Sessions are middle-truncated at 7500 tokens via
  `truncate_to_token_budget(t, 7500, 0.5, 0.45)`. That cap is below
  text-embedding-3-large's 8192 input cap.
- Batches are size 16 (Azure batch cap).
- If a session is ~25k tokens (the haystack averages ~25k tokens
  per *question*, not per session), middle-truncation drops 70% of
  the content. The truncation is recoverable for ranking only if the
  answer-bearing fragment lands in the head 30% or tail 30%. If it's
  in the middle, the embedder never sees it and cosine can't rescue
  the rank.

**This is a known-ish quality cliff but doesn't explain an order-of-
magnitude regression** — it would have been live for the 0.984 run
too. Listed for completeness because it's a real cap on max R@5.

---

## Suspect 6 — Per-question `InMemoryStorage` corpus is small (CONTEXT, not bug)

The harness creates a fresh `InMemoryStorage::new()` per question.
The corpus is only the haystack sessions for that question (~50).
That makes the task essentially "rank ~50 candidates"; R@50 is
guaranteed 1.000 (the answer is somewhere in the corpus).

This means **R@5 = 0.20 is roughly random selection out of 5**.
That, in turn, suggests the bug isn't a marginal scoring miss — it's
a fusion/boost path that's actively scrambling rank order, not just
softening it. Suspects 1 and 2 are consistent with this severity.

---

## Suggested ablation order

Each step is dev-50 only (~6 min, ~$0.10). Lock the config and
publish only after held-out runs once, per LME-D pattern.

1. **Baseline as-is.** Confirm the user's R@5 ≈ 0.20 reproduces on
   dev-50 with no harness changes. If it doesn't, the bug is
   somewhere between dev-50 and held-out — bench, run, or selection.
2. **Disable signal boosts.** Stub `apply_question_signal_boosts` to
   identity. Re-measure. If R@5 jumps materially (e.g. to >0.7),
   the boost factors need re-calibration on LME, not just LoCoMo.
3. **Disable intent tuning.** Stub `tune_for_intent` to
   `base.clone()`. Re-measure. If R@5 jumps further on the temporal
   subset, the intent thresholds need a per-dataset switch.
4. **Cap the boost window.** Try `boost_window = limit` (not
   `limit * 2`) so boosts can't pull a rank-90 result into the top-K.
5. **Drop `include_profile`** (set false explicitly in the harness).
   No-op today since profile isn't written, but a clean
   measurement should pass `include_profile: false` so a future
   refactor can't quietly inject a top result.

If those four ablations don't get back into the 0.7+ range on
dev-50, there's a deeper bug in the cosine path or BM25 — at that
point I'd add per-question debug output (top-K with cosine + BM25 +
boosted-final scores) for a handful of misses and look at where the
correct session sits before vs after each transform.

---

## Tightened reproduction recipe

The published recipe used CLI flags that don't exist on the harness
today. Correct recipe for a dev-50 run with the *current* default
RRF-based pipeline:

```bash
# Dataset (one-time)
mkdir -p /tmp/longmemeval-data
curl -fsSL -o /tmp/longmemeval-data/longmemeval_s_cleaned.json \
  https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned/resolve/main/longmemeval_s_cleaned.json

# Dev-50 with default config (no overrides)
cd rust-now
AZURE_EMBEDDING_API_KEY=<key> \
AZURE_EMBEDDING_ENDPOINT=<https://...cognitiveservices.azure.com> \
AZURE_EMBEDDING_DEPLOYMENT=text-embedding-3-large \
AZURE_EMBEDDING_API_VERSION=2023-05-15 \
cargo run --release --example longmemeval -- \
  --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \
  --subset dev

# To override the post-fusion blend (defaults: rrf_weight=0.7, cosine_weight=0.3, rrf_k=60, candidate_multiplier=3):
#   --rrf-weight 0.7 --cosine-weight 0.3 --rrf-k 60 --candidate-multiplier 3
```

The harness does **not** expose CLI switches for intent tuning,
signal boosts, profile injection, or query sanitization. Any
ablation along Suspects 1–2 above needs a small code change in
`retrieve/mod.rs` and a `cargo run` rerun.

---

## Bottom line

The "config-schema drift" framing in the retraction notice is real
but undercounts the problem. The retrieval pipeline today applies at
least three transforms (intent tuning, signal boosts, profile
injection) that the held-out doc never mentioned and the locked
config doesn't control. For a "single locked-config reproducible
benchmark" claim to hold, those transforms have to be either part of
the locked config, or disabled for the run. Neither was true.

Likely-most-impactful fixes, in order:

1. Add a `RetrieveConfig::with_intent_tuning(bool)` /
   `with_signal_boosts(bool)` / `with_profile_injection(bool)`
   so the locked config captures everything that affects ranking.
2. Re-tune on dev-50 with those off (or thoughtfully on); lock; run
   held-out once; publish.
3. Update the M9-LongMemEval plan's LME-D integrity disclosure
   pattern to require listing every active transform, not just the
   weights.
