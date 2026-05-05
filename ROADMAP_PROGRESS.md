# Roadmap progress — Ralph loop state

Source of truth for sub-phase state across iterations. Read by every iteration before deciding what to do next; updated at the start (`[WIP]`) and end (`[x]`) of every sub-phase.

Plan: [`docs/plans/M8b-M9-LongMemEval-LocalUI.md`](docs/plans/M8b-M9-LongMemEval-LocalUI.md) (read-only).

**Markers:**
- `[ ]` — not started
- `[WIP]` — in progress
- `[x]` — complete and pushed
- `[BLOCKED]` — one-line reason
- `[INTENTIONAL-DEVIATION]` — one-line reason

---

## M8b — Vector retrieval + hybrid recall

- [x] **M8b-A** — ADRs Q7 (SQLite vector strategy) + Q8 (pgvector column type) + Q9 (Embedder trait shape)
- [x] **M8b-B** — Embedder trait + 3 pre-built impls (OpenAI, Voyage, AzureOpenAI)
- [x] **M8b-C** — PostgresStorage adapter + migrations + testcontainers
- [x] **M8b-D** — BM25 implementation + Mem0 query-adaptive sigmoid
- [x] **M8b-E** — Concurrent hybrid recall (vector + BM25 → ID-merge)
- [x] **M8b-F** — Spread-attenuated entity boost rolled into M7b's diversity component
- [x] **M8b-G** — Quality gate + docs (PLAN, README, comparison)

## LongMemEval benchmark

**Embedder credentials:** user's Azure deployment is `text-embedding-3-large` (3072 dims) at `https://bbbbbjhgrehhg.cognitiveservices.azure.com`. Loaded from env vars `AZURE_EMBEDDING_API_KEY`, `AZURE_EMBEDDING_ENDPOINT`, `AZURE_EMBEDDING_DEPLOYMENT`, `AZURE_EMBEDDING_API_VERSION` (mirrors the existing `validation_suite.rs` env pattern). Never bake into source. Source: `/Users/carrickcheah/Project/root_ai/z_API/API/AZURE2EMBEDDING.md`.

- [x] **LME-A** — Harness + dataset (borrow `lme_split_50_450.json` from mempalace)
- [x] **LME-B** — Tune on dev 50 (do NOT touch held-out)
- [x] **LME-C** — Single held-out 450 run with locked RetrieveConfig (R@5=0.984)
- [x] **LME-D** — Disclose per mempalace's Benchmark Integrity pattern

## M9 — Python wheel via maturin

- [x] **M9-A** — Tooling + cross-compile setup (pyproject.toml, maturin develop locally)
- [x] **M9-B** — GitHub Actions cross-compile matrix (linux x86_64, macos arm64+x86_64, windows x64; aarch64-linux deferred to M9.1)
- [BLOCKED] **M9-C** — TestPyPI staging — needs trusted-publisher registration on test.pypi.org (workflow ready in `.github/workflows/publish-python-wheels.yml`)
- [BLOCKED] **M9-D** — Production PyPI publish — transitive on M9-C + needs publisher on pypi.org
- [BLOCKED] **M9-E** — Live Python quickstart — transitive on M9-D (needs the wheel on PyPI to run `uv add agentgc`)

## Local Web UI

- [x] **UI-A** — `Storage::dry_sweep` + `score_breakdown` + audit ring buffer (in agentgc-core)
- [x] **UI-B** — `agentgc-ui` crate scaffold (axum + Bun + React + Vite + Tailwind)
- [x] **UI-C** — 5 read-only handlers (scopes, memory, lineage, sweep preview, audit) — committed in same commit as UI-B
- [x] **UI-D** — 5 React views (scope explorer, row inspector, lineage timeline, sweep preview, recent activity) — committed in same commit as UI-B
- [x] **UI-E** — Bundle + smoke test + README writeup (screenshot embed deferred — chrome-in-claude couldn't surface on-disk path; manual save is a 30s follow-up)

---

## Done definition (cumulative)

All four boxes checked when:
- [x] M8b — vector retrieval ships with ~200 tests passing (actual: 268)
- [x] LongMemEval R@5 reported honestly in `docs/validation/2026-05-05-longmemeval-held-out.md` (R@5=0.984, n=450)
- [BLOCKED] M9 — wheels build green via `build-python-wheels.yml`; publish to PyPI blocked on trusted-publisher registration (the `publish-python-wheels.yml` workflow is ready)
- [x] Local UI — `agentgc-ui --storage sqlite://path` boots and all 5 views render correctly (verified via chrome-in-claude browser screenshots; UI-E)

When all sub-phases above are `[x]` or `[INTENTIONAL-DEVIATION]` AND all four bundle done-definitions are met AND every commit is pushed, output exactly: `DONE`.
