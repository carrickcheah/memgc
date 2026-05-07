# MemGC × LongMemEval — dev-50 tuning — **RETRACTED 2026-05-07**

> **⚠️ RETRACTED.** The dev-50 results below were the parent of the
> retracted held-out R@5 = 0.984
> ([`2026-05-05-longmemeval-held-out.md`](./2026-05-05-longmemeval-held-out.md))
> and use the same broken configuration schema (`vector_weight` /
> `bm25_weight` — fields that no longer exist on the current
> `RetrieveConfig`). The reported R@5 = 1.000 perfect dev score is
> **withdrawn**. The doc is retained as audit trail only.
>
> Re-tuning on a fresh dev split with the current RRF-based
> `RetrieveConfig` is required before any new headline number can be
> published.

---

## Original document below — retracted, retained for audit only

Generated: 2026-05-05
Embedder: Azure OpenAI `text-embedding-3-large` (3072-dim)
Storage: `InMemoryStorage` (process-local, brute-force cosine + in-process BM25)
Subset: `dev` (50 questions per `lme_split_50_450.json`)
Granularity: session (one Memory per haystack session, content = concatenation of user turns)
LLM rerank: **none** (pure retrieval)

> **Benchmark integrity.** This document records tuning runs against the
> dev 50 only. The held-out 450 are untouched until the locked-config
> run in [`2026-05-05-longmemeval-held-out.md`](./2026-05-05-longmemeval-held-out.md)
> (LME-C). Modifying `RetrieveConfig` after that doc lands contaminates
> the publishable score; if a config change is needed, the held-out
> run must be discarded and re-executed once.

---

## TL;DR

Locked configuration (highest dev R@5 — `1.000` perfect):

```rust
RetrieveConfig {
    limit: 10,
    vector_weight: 0.7,
    bm25_weight: 0.3,
    candidate_multiplier: 3,
}
```

The library default (`0.6 / 0.4 / 3`) hit dev R@5 = `0.980`. Shifting
weight toward the semantic channel rescued the one
`single-session-assistant` question that the default missed and pushed
the R@5 to `1.000`. Library default is unchanged — the locked tuning
config is passed to LME-C explicitly via CLI flags.

---

## Configurations swept

| Config | vector_weight | bm25_weight | candidate_multiplier | Notes |
| --- | --- | --- | --- | --- |
| lexical-only | 0.0 | 1.0 | 3 | BM25 only — sanity baseline |
| balanced | 0.5 | 0.5 | 3 | |
| **default** | 0.6 | 0.4 | 3 | `RetrieveConfig::default()` |
| **more-vector (locked)** | **0.7** | **0.3** | **3** | semantic-leaning |

Reproduction (the locked config):

```bash
AZURE_EMBEDDING_API_KEY=... \
AZURE_EMBEDDING_ENDPOINT=https://<resource>.cognitiveservices.azure.com \
AZURE_EMBEDDING_DEPLOYMENT=text-embedding-3-large \
AZURE_EMBEDDING_API_VERSION=2023-05-15 \
cargo run --release --example longmemeval -- \
  --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \
  --subset dev \
  --vector-weight 0.7 --bm25-weight 0.3 --candidate-multiplier 3
```

---

## Results

### Overall (dev n=50)

| Config | R@1 | R@3 | R@5 | R@10 | NDCG@5 | NDCG@10 | wall |
| --- | --- | --- | --- | --- | --- | --- | --- |
| lexical-only (0.0/1.0/3) | 0.820 | 0.920 | 0.920 | 0.960 | 0.851 | 0.870 | 0.1s |
| balanced (0.5/0.5/3) | 0.880 | 0.960 | 0.980 | 1.000 | 0.922 | 0.931 | 389s |
| default (0.6/0.4/3) | 0.900 | 0.980 | 0.980 | 1.000 | 0.935 | 0.946 | 362s |
| **more-vector (0.7/0.3/3) — locked** | **0.900** | **0.960** | **1.000** | **1.000** | **0.945** | **0.949** | **374s** |

### Per-question-type R@5 (locked config 0.7/0.3/3)

| question_type | n | R@5 |
| --- | --- | --- |
| knowledge-update | 9 | 1.000 |
| multi-session | 18 | 1.000 |
| single-session-assistant | 2 | 1.000 |
| single-session-preference | 5 | 1.000 |
| single-session-user | 7 | 1.000 |
| temporal-reasoning | 9 | 1.000 |

For comparison, the `0.6/0.4` default config missed one
`single-session-assistant` question (R@5 = 0.500 in that bucket).
That question was rescued by raising `vector_weight` from 0.6 to 0.7
— the embedder finds the answer session with stronger cosine
similarity than BM25 finds keyword overlap.

---

## Observations

- **The semantic channel dominates on this benchmark.** The lexical
  baseline already hits 0.92, but every percentage point above that
  comes from vector cosine. Pushing `vector_weight` from 0.6 to 0.7
  lifts R@5 by 2 points; pulling it down to 0.5 holds the line at
  0.98 (no degradation, but no gain over default).
- **NDCG@5 monotonic in vector weight.** 0.851 → 0.922 → 0.935 →
  0.945 across the four configs, even when R@5 plateaus. The vector
  channel pushes correct sessions higher in the ranking, not just
  into the top-K.
- **`single-session-assistant` is the residual hard category** —
  only 2 dev questions fall under it, but they're the ones that
  separate "good config" from "great config". Worth verifying
  on held-out where the n is larger.
- **Wall time per question ≈ 7s with the embedder**, dominated by
  Azure round-trips. The 8192-token-input cap (5% of sessions blow
  it) is handled by middle-truncating to 7500 tokens; we see no
  HTTP 400s after that fix.

---

## Methodology

- One Memory row per session, content = concatenation of `user` turns
  (matches mempalace `longmemeval_bench.py:183-198`'s session-granularity
  baseline).
- Embedder requests batched in groups of 16 to respect
  `AzureOpenAIEmbedder::MAX_BATCH_SIZE`.
- Each question gets a fresh `InMemoryStorage` so cross-question state
  never leaks.
- `retrieve_hybrid` runs vector cosine (`InMemoryStorage::search_by_embedding`)
  and BM25 (`Storage::search_by_text`) concurrently via `tokio::join!`,
  then ID-merges with the configured weights.
- Top-K rankings are deduplicated by session_id (the row's `tags[0]`)
  before scoring, so a session that surfaces on both channels doesn't
  double-count.
- Scoring follows mempalace's contract: `recall_any@K` = 1 if any
  `answer_session_id` is in the top-K's session_ids; NDCG uses the
  binary-relevance form with the standard log₂ discount.

---

## Held-out run

Locked config above is the input to LME-C. See
[`2026-05-05-longmemeval-held-out.md`](./2026-05-05-longmemeval-held-out.md)
once that doc lands.
