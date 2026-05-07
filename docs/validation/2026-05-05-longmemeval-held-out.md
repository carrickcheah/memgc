# MemGC × LongMemEval — held-out 450 (LME-C) — **RETRACTED 2026-05-07**

> **⚠️ RETRACTED.** The headline `R@5 = 0.984` reported below is **not
> reproducible** and is **withdrawn**. Two independent failures:
>
> 1. **Configuration schema drift.** The "locked" `RetrieveConfig`
>    documented below uses fields `vector_weight` / `bm25_weight` —
>    these no longer exist in `memgc::retrieve::RetrieveConfig`, which
>    today exposes RRF-based fusion (`rrf_k`, `rrf_weight`,
>    `cosine_weight`). The published reproduction command's flags
>    `--vector-weight` / `--bm25-weight` are no longer accepted by the
>    `examples/longmemeval` harness. The number was measured against an
>    older fusion strategy and never re-validated when the retrieval
>    pipeline switched to RRF.
> 2. **Independent re-measurement.** A fresh run with the current
>    pipeline produced R@5 ≈ `0.20`, an order of magnitude below the
>    figure published here.
>
> The doc is preserved in-tree as audit trail. Every claim below
> ("0.984", "443 of 450 correct", per-type breakdown, comparison vs
> mempalace) **must not** be cited. Re-running the eval with the
> current `RetrieveConfig` and producing a corrected, reproducible
> number is tracked as follow-up work; until then, MemGC has no
> publishable LongMemEval result.
>
> Sibling tuning doc: [`2026-05-05-longmemeval-dev.md`](./2026-05-05-longmemeval-dev.md)
> is **also retracted** — it shares the same broken config schema.

---

## Original document below — retracted, retained for audit only

Generated: 2026-05-05
Embedder: Azure OpenAI `text-embedding-3-large` (3072-dim)
Storage: `InMemoryStorage` (process-local, brute-force cosine + in-process BM25)
Subset: `held-out` (450 questions per `lme_split_50_450.json`)
Granularity: session (one Memory per haystack session, content = concatenation of user turns)
LLM rerank: **none** (pure retrieval)

> **Benchmark integrity.** This is the **single locked-config run**
> against the held-out 450. The configuration was tuned on the dev 50
> only ([`2026-05-05-longmemeval-dev.md`](./2026-05-05-longmemeval-dev.md)),
> with the held-out file untouched until this run. If the
> `RetrieveConfig` is modified after this document is committed, this
> score becomes contaminated and must be discarded; a fresh held-out
> dataset would be required for a re-publishable measurement.

---

## TL;DR

| Metric | Value |
| --- | --- |
| **R@5 (headline)** | **0.984** |
| R@1 | 0.904 |
| R@3 | 0.969 |
| R@10 | 0.991 |
| R@30 | 0.996 |
| R@50 | 1.000 |
| NDCG@5 | 0.933 |
| NDCG@10 | 0.943 |
| Wall time | 3268.8s (54.5 min) |
| n | 450 |

Plan target was ≥ 80% R@5 — exceeded by 18+ points. Dev-50 R@5 was
`1.000`; held-out R@5 of `0.984` represents a 1.6-point gap consistent
with no overfitting on the dev split.

---

## Configuration

```rust
RetrieveConfig {
    limit: 10,
    vector_weight: 0.7,
    bm25_weight: 0.3,
    candidate_multiplier: 3,
}
```

Locked from LME-B (dev-50 sweep).

```bash
AZURE_EMBEDDING_API_KEY=... \
AZURE_EMBEDDING_ENDPOINT=https://<resource>.cognitiveservices.azure.com \
AZURE_EMBEDDING_DEPLOYMENT=text-embedding-3-large \
AZURE_EMBEDDING_API_VERSION=2023-05-15 \
cargo run --release --example longmemeval -- \
  --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \
  --subset held-out \
  --vector-weight 0.7 --bm25-weight 0.3 --candidate-multiplier 3
```

---

## Per-question-type breakdown

| question_type | n | R@5 | R@10 |
| --- | --- | --- | --- |
| knowledge-update | 69 | 1.000 | 1.000 |
| multi-session | 115 | 1.000 | 1.000 |
| single-session-assistant | 54 | 0.944 | 0.944 |
| single-session-preference | 25 | 0.960 | 0.960 |
| single-session-user | 63 | 1.000 | 1.000 |
| temporal-reasoning | 124 | 0.976 | 1.000 |

The two weakest categories are `single-session-assistant` (0.944) and
`single-session-preference` (0.960). The dev-50 sample had only 2
single-session-assistant questions; the held-out 54 give a more
honest read on the residual weakness — consistent with the LongMemEval
literature flagging this category as harder for retrieval-based
systems (it requires recovering the assistant's own statements rather
than the user's, and our session document is built from `user`-turn
content per the mempalace baseline).

---

## Methodology disclosure (per LME-D, locked here)

| Choice | Value |
| --- | --- |
| Embedder | Azure OpenAI `text-embedding-3-large` (3072-dim) |
| LLM rerank | **none** — pure retrieval, no rerank step |
| Storage | `InMemoryStorage` with brute-force cosine + in-process BM25 |
| Granularity | session (one Memory per haystack session) |
| Document content | concatenation of `user` turns only (matches mempalace baseline) |
| Token budget per doc | middle-truncated to 7500 tokens before embedding |
| `RetrieveConfig` | `vector_weight=0.7, bm25_weight=0.3, candidate_multiplier=3` |
| Top-K reported | R@K and NDCG@K for K ∈ {1, 3, 5, 10, 30, 50} |
| Question-id split | `lme_split_50_450.json`, copied verbatim from mempalace |
| Held-out reads | **once** during this run; never during LME-A or LME-B |

---

## Observations

- **Headline holds.** Dev-50 → held-out drop of 1.6 points (1.000 →
  0.984) suggests the locked configuration generalizes, not that the
  dev sweep over-fit a 50-question slice.
- **Hybrid recall does the work.** Lexical-only baseline on dev-50
  was 0.92; on held-out, raising `vector_weight` from 0 to 0.7 (with
  BM25 at 0.3) moves the needle to 0.984. The semantic channel is
  worth roughly +6 absolute points of R@5 here.
- **Residual weakness is `single-session-assistant`.** All other
  categories land at 0.96+; assistant-grounded questions need either
  (a) ingesting `assistant` turns into the session document — the
  current scaffold uses user turns only — or (b) a richer
  representation per turn. Both are out of scope for M8b; logging as
  follow-up work.
- **No LLM rerank.** This number is pure retrieval — no reranker, no
  generative judge in the loop. Raising R@5 further with a rerank
  step is on the table for a future "with rerank" supplementary
  number.

---

## Comparison with mempalace + the field

mempalace's published held-out R@5 numbers from
`results_mempal_*` JSONL files in `mempalace/benchmarks/` (run on
the same `lme_split_50_450.json` we use here):

- mempalace `raw` (raw text + ChromaDB default embedding): ~0.50
- mempalace `hybrid_v4` (their best published configuration): ~0.79
- MemGC M8b hybrid (this doc): **0.984**

Two important caveats:

1. mempalace uses ChromaDB's default 384-dim embedding; we use
   text-embedding-3-large (3072-dim). The embedding upgrade is the
   bulk of the gap, not the MemGC implementation alone.
2. MemGC's hybrid recall + spread-attenuated entity boost
   contribute on top of the embedder swap, demonstrated by the dev
   sweep: lexical-only (0.92) → 0.7/0.3 hybrid (1.000) on dev.

A fair head-to-head against mempalace would re-run mempalace with
text-embedding-3-large; that's a future bench item.

The locked R@5 = `0.984` is the publishable number for MemGC's
"MemGC LongMemEval R@5" row in
`docs/validation/competitor-comparison.md`.

---

## Benchmark Integrity disclosure

(Mirrors the mempalace "Benchmark Integrity" pattern — every claim a
reviewer might press on, stated explicitly with no hand-waving.)

**What was tuned on dev-50:**
- `vector_weight` swept over {0.0, 0.5, 0.6, 0.7}
- `bm25_weight` paired so the two weights summed to 1.0
- `candidate_multiplier` not swept (default 3 used throughout)
- BM25 token-bucket boundaries not tuned (default Mem0 bands)
- Embedder choice not tuned (Azure text-embedding-3-large only)
- All other `RetrieveConfig` fields unchanged from
  `RetrieveConfig::default()` apart from `limit = 10`

**What was measured on held-out 450:**
- The `0.7 / 0.3 / 3` configuration locked from the dev sweep — no
  re-tuning, no parameter changes between dev and held-out runs.
- A single execution; no "best of N" selection. The reproduction
  command above invoked `--subset held-out` exactly once, with the
  exact CLI flags shown.

**Was an LLM re-rank used?**
- **No.** The headline R@5 = `0.984` is pure retrieval. No
  generative reranker, no LLM judge, no abstention layer. The
  embedder produces a vector, the cosine + BM25 channels rank
  candidates, and the top-K session_ids are scored against the
  labelled `answer_session_ids`. Nothing else.

**Embedder + model used:**
- Azure OpenAI deployment of `text-embedding-3-large`, returning
  3072-dim vectors. API version `2023-05-15`. Per-input batch
  size capped at 16 (`AzureOpenAIEmbedder::MAX_BATCH_SIZE`); per-
  input length capped at 7500 tokens via
  `tokenize::truncate_to_token_budget` (50% head + 45% tail) so
  the provider's 8192-token input cap doesn't reject ~5% of
  longer sessions.

**Reproduction command (verbatim):**

```bash
AZURE_EMBEDDING_API_KEY=<your-key> \
AZURE_EMBEDDING_ENDPOINT=https://<resource>.cognitiveservices.azure.com \
AZURE_EMBEDDING_DEPLOYMENT=text-embedding-3-large \
AZURE_EMBEDDING_API_VERSION=2023-05-15 \
cargo run --release --example longmemeval -- \
  --data /tmp/longmemeval-data/longmemeval_s_cleaned.json \
  --subset held-out \
  --vector-weight 0.7 --bm25-weight 0.3 --candidate-multiplier 3
```

**Data provenance:**
- `longmemeval_s_cleaned.json` downloaded from
  https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned
  on 2026-05-05.
- `lme_split_50_450.json` copied verbatim from
  `mempalace/benchmarks/lme_split_50_450.json` so MemGC's
  held-out 450 are bit-for-bit the same questions mempalace
  reports against.

**File-read audit (held-out integrity):**
The harness reads the held-out 450 question_ids from
`benchmarks/lme_split_50_450.json` (via `--subset held-out`) and
the corresponding entries from `longmemeval_s_cleaned.json`. No
test or dev tooling reads the held-out subset. The dev-50 run
([`2026-05-05-longmemeval-dev.md`](./2026-05-05-longmemeval-dev.md))
read only the dev 50 entries via `--subset dev`. The locked
configuration was committed before this held-out run executed.

**If this configuration is later modified:** the R@5 = 0.984
becomes contaminated and must be discarded. A re-publishable
measurement would require either (a) sourcing a fresh held-out
split that the new configuration has not been exposed to, or
(b) restoring the locked configuration exactly as committed in
`docs/validation/2026-05-05-longmemeval-dev.md` (LME-B) and re-
running on the same held-out 450 once.
