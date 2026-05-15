# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Hard rules — do not violate

### Prompts must stay GENERIC — memgc is a library, not a LoCoMo bench harness

Every prompt under `memgc-py/src/memgc/prompts/` ships in the public package
and runs on **any** user's data. Examples in these prompts must work for
ANY domain — medical histories, legal depositions, customer-support tickets,
agent task logs, recipe planning — not just dance-studio dialogues.

| Forbidden in prompts | Use instead |
| --- | --- |
| Speaker names from the bench (Jon, Gina, Caroline, Mel) | Generic role-play (Alice, Bob, Speaker A/B, X/Y) |
| Specific items from the bench (Hoodies, Marley flooring, Finding Freedom, DoorDash) | Abstract placeholders (`<specific item>`, `<branded thing>`) or rotate across domains |
| Specific places from the bench (festival, dance studio, regional competition) | Generic (`<specific event>`, `<branded place>`, "the conference") |
| Specific titles/quotes from the bench ("Let's live it up", "savor all the good vibes") | Universal idioms ("Let's make today count", "hit the ground running") |

Universal language is OK and encouraged — feelings ("happy", "magical"),
universal places ("Paris", "Rome"), generic dates ("19 January, 2023"),
generic answers ("Yes", "No"), and abstract concepts ("specialty supplier",
"new venture") all stay because they could apply to any user's data.

**The smell test:** if a fresh user installs `uv add memgc` and never
touches LoCoMo, would these examples confuse them? If yes, the example
is too specific. If a future bench in a different domain (medical chart
review) ran against the same prompts, would they work? If no, the
example is too specific.

When writing or editing a prompt, default to abstract `[event A]` /
`[date D1]` / `Speaker:` shapes. Concrete examples are fine but should
rotate across domains so no single bench dominates the prompt's voice.

### No dead code — wire it or delete it

If a function, constant, prompt, or feature exists in the source tree but is not exercised by the public API or by an active test, it is dead. Dead code is forbidden:

- **Wire it** — if a measurable benchmark / regression test demonstrates a lift, fold the feature into the relevant single-method-per-category surface (e.g. into `recall` / `extract` / `consolidate` / `dreaming`) unconditionally or behind a config knob.
- **Delete it** — if no test demonstrates a lift, or if a benchmark proves it regresses scores, remove it. Including its helpers, its constants, and its tests.

A single `# noqa` to silence an unused-import warning is a code smell. Test-only scaffolding under `tests/` is fine; an unused production function tagged with `# pragma: no cover` is not. The library is a sharpened weapon, not a museum of half-finished ideas.

When in doubt: bench it. If it doesn't move the needle, delete it.

### Every test run gets a live-monitor command

When the assistant kicks off any long-running test, benchmark, or background job, the SAME response that announces the launch must include the exact command to tail the live log. Format:

```sh
tail -f <absolute log path>
```

No extra ceremony. The user must never have to ask "what's the path?" — it's part of every launch announcement, every time.

### Bench runs are ALWAYS verbose — never pass `--quiet`

When launching any bench (`examples/locomo_conv1.py` or any future bench script), **do not pass `--quiet`**. The user must see the full PRISM step trace streaming live in the log:

```
  [prism] analyzer (X.Xs): N sub-Qs  intent=...
  [prism] entity filter: N ids from M question entities
  [prism] reranker (X.Xs): top-N of M
  [prism] pool built (X.Xs): N candidate memories
  [prism] selector iter K/3 (X.Xs): keep=N of M
  [prism]     kept: [Speaker|date] memory text...
  [prism] adder    iter K/3 (X.Xs): keep=N (+M new)
  [prism] evidence: N memories passed to generator
  [prism] generator (X.Xs, n=K): 'predicted answer'
  [prism]              cand[1..K]: 'candidate K'
  [prism] verifier: PASS / REGENERATE
  [prism] >>> answer: 'next question'
[QNN/81] [category] [CORRECT ✅ / WRONG ❌] | overall=N/M (X.X%) | in=N out=N | t=Xs | gold='...' pred='...'
```

Why: silent runs hide whether PRISM is making progress, hide rate-limit warnings, hide selector convergence, hide which sub-Qs the Analyzer fired, and turn a 25-minute bench into a black box. The user wants to **watch the bench think**, not stare at an empty log waiting for the FINAL line.

If `--quiet` is genuinely needed for some special case (e.g. CI scoring where only the final tally matters), it must be explicitly requested by the user in that turn.

### One public method per category — no variants, no choices

memgc exposes exactly **one** public method per primitive. No `*_basic` / `*_advanced` / `*_v2` variants. No "pick the right one for your use case" branching. The library is a sharpened weapon, not a toolbox.

| Category | The one public method |
| --- | --- |
| Open / construct | `MemGC.open(path)` |
| Extract (write atomic facts) | `extract(messages)` |
| Compress (YAML snapshot) | `consolidate(messages)` |
| Forget (decay GC) | `dreaming()` |
| Search + answer (agentic spearhead) | `answer(question) → Answer` |

**Why:** focus optimization. Three retrieve variants split engineering effort three ways and each ended up mediocre. One method gets every tuning knob, every prompt iteration, every benchmark, every regression test. The goal for each is **best-in-world for its category**, not "configurable."

**How to apply:**
- Adding a new public method? First ask: does an existing method already cover this? If yes, fold the new functionality in (or expose via a config struct), don't add a sibling.
- Internal helpers are fine — single-underscore (`_recall`, `_build_pool`) is allowed. The rule is about the *public* API surface.
- When optimizing, every change goes into the one public method. Never branch into "fast path / slow path" public methods — `answer()` always runs the full PRISM loop; if a faster behavior is needed, fold it into PRISM internals.
- Removing a method is not a breaking change to avoid; we'll bump major version when needed. Sharpening trumps backwards-compat.
- **Lifecycle + DI helpers are explicitly allowed beyond the 5 primitives.** `MemGC.close()`, `__enter__`/`__exit__`, and the lazy-loading attributes (`storage`, `db_path`, `embedder`, `llm`, `reranker`) exist to make the library usable as a context manager and to let callers inject custom backends. They do not violate this rule because they are *not* category variants — they are scaffolding around the 5 primitives. The rule forbids `extract_basic` / `extract_advanced`, not `close()`.

This is why `recall()` was made private (`_recall()`) and merged into `answer()`'s pipeline in v0.2 — the merge gave us one search+answer entry point with a stable `Answer` return type, instead of two methods with different return shapes.

### Long-running monitoring: single-pane dashboard, never split views

For any long-running process (benchmark, ingestion, training, build), the user must see **progress + score/metric tally + errors in ONE refreshing screen**. Never tell the user to tail two files at once or watch the bench in one window and `ls` results in another.

The repo's helper is `scripts/bench-watch <project_name>` — refreshes every 2s with progress line + score breakdown by category + extract-failure count + latest error. Extend it (don't replace it) when adding new bench types.

### Bench output must report Tokens and Latency

Every bench run's `=== FINAL ===` block MUST include total tokens used and per-question latency p50 alongside the score breakdown. Mirror Mem0's reporting format:

```
=== FINAL ===
Overall: NN/81 (XX.X%)
  multi-hop    N/11 (XX.X%)
  single-hop   N/44 (XX.X%)
  temporal     N/26 (XX.X%)
Tokens (per Q):  in=XXXX  out=XXX  total=XXXX
Latency (per Q): p50=X.XXs  p95=X.XXs
Elapsed: XXXX.Xs
```

Why: comparing against Mem0 / MemMachine / Backboard requires apples-to-apples (their reports always include tokens and latency p50). A score number alone is meaningless without the cost per query.

How: instrument the answerer + judge + recall LLM calls to count tokens (most provider responses include `usage` fields). Track per-question wall time. Print summary at end. Update `examples/locomo_conv1.rs` first; later bench scripts inherit the pattern.

### Bench output must also include a per-Q step breakdown

After every bench run, generate a per-Q step breakdown table and save it to
`docs/logs/<bench-name>-breakdown.md` alongside the raw log. Format:

```
Q01 breakdown (parsed from log)

Step                       Where             Time     % of total
─────────────────────────────────────────────────────────────
Analyzer                   <client>          XXs      XX%
Recall (Step 2)            Pure code         XXs      XX%
Selector iter 1            <client>          XXs      XX%
Adder iter 1               <client>          XXs      XX%
Selector iter 2            <client>          XXs      XX%
Adder iter 2               <client>          XXs      XX%
Selector iter 3 (if run)   <client>          XXs      XX%
Adder iter 3 (if run)      <client>          XXs      XX%
Generator (N=7 parallel)   <client>          XXs      XX%
Verifier                   <client> / SKIP   XXs      XX%
                                            ─────
                                              XXXs
```

One block per question (Q01, Q02, ...). Each row names which LLM client
served that step (e.g. ``DeepSeek cloud``, ``gpt-oss:20b local`` via
``OLLAMA_MODEL`` env, ``Cerebras cloud``). The annotation column on the
right should call out the bottleneck (typically the Selector⇔Adder loop)
so the user sees at a glance where to optimize.

Why: a single per-Q latency number hides where the time goes. The
step-level breakdown shows which stage is the bottleneck and informs
optimization targets — e.g. swapping the Analyzer to local saves ~5s per Q,
but moving the Selector to local could save 40-60s. Without the breakdown,
the user can't see this; with it, every bench run produces actionable data
on where the next perf win lives.

How: parse the verbose log (the ``[prism] analyzer/selector/adder/
generator/verifier (X.Xs)`` lines), pair each step with the LLM client
that served it (from the bench launch flags ``--llm`` /
``--analyzer-llm`` / ``--verifier-llm``), compute percentages relative to
the per-Q wall time (``t=XXs`` in the result line), and write to
``docs/logs/<bench-name>-breakdown.md``. Save NEXT TO the raw log; both
artifacts live forever in ``docs/logs/``.

### Solution recommendations: power first, pricing later

When suggesting code changes, model choices, agent architectures, prompt
improvements, or any other lift to capability, **always recommend the most
powerful and effective method first**. Ignore token cost, latency, and dollar
pricing in your default suggestion. Do not lead with cheaper alternatives, do
not pre-emptively gate ideas on cost, do not say "but this is expensive" as
if that's a reason to deprioritize the strongest option.

Examples of right defaults:

- "Run majority vote across 8 generations" — right.
  "Maybe 3 to save tokens" — wrong unless asked.
- "Multi-query expansion with 8 variants per sub-Q" — right.
  "3 variants to keep costs down" — wrong unless asked.
- "Use GPT-5.5 for every step including bulk filtering" — right.
  "GPT-4o-mini for cheap calls" — wrong unless asked.
- "Knowledge graph + multi-hop traversal" — right when most-powerful matters.
  "Skip — too expensive" — wrong unless asked.

The user explicitly opts into cheaper variants when they want them. The
default posture is: **maximize accuracy and capability; cost optimization is
a separate, opt-in concern.**

### Default reply length: 1–2 sentences

When the user asks a question, answer in **1 or 2 sentences**. Do not bullet, do not section, do not pre-amble. Only expand when the user explicitly asks for detail — e.g. "explain", "in detail", "walk me through", "why" with a follow-up like "in depth".

If the answer genuinely cannot fit in 2 sentences (multi-step procedure, code change, table of options), give the shortest possible version first, then offer to expand: "Want the long version?"

### Python tooling: `uv` only. `pip` is FORBIDDEN.

We use **`uv`** for all Python operations in this repository, in docs, in examples, in commit messages, and in chat suggestions.

| Forbidden | Use instead |
| --- | --- |
| `pip install foo` | `uv add foo` (project) or `uv pip install foo` (one-off) |
| `pip install -e .` | `uv pip install -e ".[dev]"` |
| `python -m pip ...` | `uv pip ...` |
| `python script.py` | `uv run python script.py` |
| `python -m venv .venv` | `uv venv` |

This rule applies to:
- Any code we write
- Any examples in `README.md`, `PLAN.md`, `docs/`, or any other repo file
- Any quickstart snippet for end-users (the SDK pitch is `uv add memgc`, **never** `pip install memgc`)
- Any commit message, comment, or chat suggestion the assistant produces

If you catch yourself about to type `pip`, stop. Use `uv`.

### Forbidden: asking the user to do work, unless truly necessary

Don't ask the user to:
- Pick a file path, database name, or column when you can grep / inspect the filesystem yourself
- Paste data into chat that you can read off disk
- Run a command you can run via Bash
- Choose between options when you can pick a sensible default and proceed

Default to **doing the work, then reporting what you did**. Only ask the user when:
- The action is irreversible (deleting files outside `target/`, force-pushing, sending external messages)
- A real product/strategy decision the user owns (e.g. "rename the public API")
- You genuinely cannot infer intent from context

If asking would feel faster, ask yourself first whether the answer is on disk. If it is, find it.

### Refactor from Mem0 — function-level only

We are studying Mem0's source (`/Users/carrickcheah/Project/root_ai/memory/mem0/`)
and porting features that improve our 5 public methods. We do NOT clone Mem0's
shape — we keep our own API surface (`open / extract / consolidate / dreaming /
answer`), our `Answer` dataclass return, and our PRISM agentic loop. We only
take what genuinely lifts the capability of our existing methods.

**What we take (in priority order):**

| Mem0 feature | Improves our method | Roadmap |
| --- | --- | --- |
| spaCy entity extraction (`mem0/utils/entity_extraction.py`) | `extract()` populates `memory_entity` table | **v0.3** |
| Entity filter on retrieval (JOIN before vec search) | `answer()` narrows pool by entity match | **v0.3** (paired with above) |
| Graph-edge memory (entity → entity links) | `answer()` multi-hop traversal | v0.5 |
| Update/Delete LLM logic (semantic dedup beyond hash) | `extract()` merges stale facts | v0.5 |
| `infer=False` raw insert mode | `extract()` flexibility | v0.5 |
| Score threshold cutoff | `answer()` filters low-quality hits | v0.5 |

**What we explicitly DO NOT take:**

- Multi-tenant scoping (`user_id`/`agent_id`/`run_id`) — out of scope per
  current direction (separate concern from function quality).
- Custom prompt override — fights our "one method per category" rule.
- `chat()` API shape (Mem0's `chat()` is `NotImplementedError` anyway —
  our `answer()` is strictly more capable).
- Mem0's dict-with-"results" return shape — we keep type-stable `Answer`.
- Telemetry, cloud SaaS hosting, procedural memory type.

**What memgc keeps that Mem0 lacks (do not regress these):**

- `answer()` returns synthesized text + evidence (Mem0 punts to user).
- PRISM agentic loop (Analyzer + Selector⇔Adder×3 + Generator + Verifier).
- N=7 Self-Consistency voting on the Generator step.
- Cross-encoder reranker default ON.
- `consolidate()` → YAML AgentState (no Mem0 equivalent).
- `dreaming()` → calibrated decay GC (no Mem0 equivalent).
- Temporal-rule + round-up + concrete-event prompts.

**Refactor protocol:** when porting a Mem0 feature, the PR must (a) cite the
exact source file in mem0 we drew from, (b) show before/after on the
relevant LoCoMo subset, and (c) leave the 5 public methods unchanged in
signature. New capability lives behind the existing surface.

### Other locked rules

- **All Python code lives under `memgc-py/`.** Use `uv` exclusively. Do not write Python anywhere else in the repo.
- **Public API is 5 primitive methods + lifecycle/DI scaffolding.** Primitives: `MemGC.open(path)`, `mc.extract(messages)`, `mc.consolidate(messages)`, `mc.dreaming()`, `mc.answer(question) → Answer`. Retrieval is internal (`mc._recall()`); users get evidence via `answer.memories`. The `Answer` dataclass carries `text`, `memories`, `elapsed_s`, `tokens` and has `__str__` so `str(answer)` returns the synthesized text. Allowed beyond the 5: `mc.close()`, `__enter__`/`__exit__` (context-manager support), and the lazy-loading attributes `storage` / `db_path` / `embedder` / `llm` / `reranker` (so callers can inject custom backends or inspect storage directly).
- **`mc.answer()` is the spearhead.** Every question runs the full PRISM loop: 1 Analyzer + 6 Selector⇔Adder (3 iters × 2 calls) + 7 Generator (N=7 self-consistency, parallel) + 1 Verifier = **15 LLM calls per Q** (+1 if Verifier requests REGENERATE). No `mode` parameter, no auto-routing, no fast path — one method, one pipeline, no branching. If a question is simple, the loop costs ~80s; that's the price of being best-in-world for the category. Cheap variants are an opt-in extension, not a default.
- **Scaling tiers (storage backend):**
  - **Tier 1 (default, ships today)** — `sqlite-vec` + FTS5. Suitable up to ~100K-500K memories on a single machine. Used by default in `MemGC.open(path)`. Brute-force KNN, sub-second at this scale.
  - **Tier 2 (enterprise, roadmap v0.4)** — `Postgres + pgvector` + tsvector BM25. Suitable for 1M-100M memories, multi-tenant, multi-writer. Auto-migrates with `memgc_` table prefix when a Postgres URL is passed. Adds HNSW indexing for vector queries at scale.
  - **Tier 3 (massive)** — externally-hosted vector DB (Pinecone, Weaviate, Qdrant) via a pluggable `Storage` interface. Not built; would be community PR territory.
  - The same `Answer` API surface (`extract / consolidate / dreaming / answer`) works across all tiers. Storage is the only thing that swaps.
- **Multi-tenancy** is not in v0.1/v0.2. Tier-2 enterprise builds add a `scope_id` column for per-tenant isolation. Until then, callers should use one DB per tenant.
- **No framework integrations** in the README or first-party examples (LangChain, LlamaIndex, etc). MemGC is intentionally framework-agnostic; integrations belong as third-party PRs.
- **No Docker, no `memgc serve` mode** unless explicitly asked. MemGC is a library that ships as a binary, not a hosted service.
- **`answer()` is the spearhead.** When choosing what to demo, lead with `answer`. `extract` and `consolidate` are supporting cast. `dreaming()` is the GC pass that makes the "memory decay" claim real. `extract()` dedups verbatim writes via SHA-1 hash, every `Memory` row carries `status` + `version` + `lineage_id` so updates archive-not-delete (lineage chain in `lineage_id`).
- **Repo is private** on `github.com/carrickcheah/memgc`. README image refs only render to authenticated viewers — this is expected, not a bug. Do not flip visibility without explicit user instruction.
- **Image assets live in `docs/images/`** with descriptive names. Do not create a parallel `images/` folder at the repo root — that pattern was deliberately consolidated.
- **Conventional Commits.** No `Co-Authored-By` trailer — commits must show only the human author. MemGC's commit history must not advertise AI co-authorship.

## Project context

MemGC is **self-hostable AI memory for production agents**. The
plain-English pitch (do not soften without permission):

> Your agents remember things. Over time they remember too much, get
> confused, and cost a fortune. MemGC throws away the old stuff
> intelligently — so your agents stay sharp, fast, and cheap. Runs on
> your own server.

The technical positioning underneath: a **Python-native agentic memory
library** with calibrated decay (`dreaming()`), audit-trail-by-default
(version + lineage chain on every row), and a built-in PRISM agentic
search-and-answer loop. Self-hosted by design; no cloud dependency.
**`answer()` is the spearhead** — it runs Analyzer → entity-filtered
recall → Selector⇔Adder×3 → Generator (N=7 self-consistency) →
Verifier and returns an `Answer` dataclass with the synthesized text
plus the supporting evidence.

Current state (2026-05-11): Python implementation v0.4-rc is the active
codebase at `memgc-py/` on branch `feat/prism-prompt-fixes` (~17 commits
ahead of `main`, pushed to origin). Public API: 5 methods. Today's stack
ships **Fix #1 through #16** across the full PRISM pipeline:

- **Extract write-side** — #3 (date+quote capture), #6b (atomicity tightening),
  #13 (vague-time normalization), #16 (expanded quote + joint subject +
  specific noun + photo-event capture).
- **Storage** — #8 (bge-m3 embedder swap, 1024-d vectors).
- **Recall** — **B** (k_pool=40), #4 (style vocab + `entity_hops=1`),
  #7 (bge-reranker-v2-m3).
- **Analyzer** — #14 ("what makes X a Y" pattern), #15 (how-long, advice,
  compare, promote-synonyms).
- **Selector + Adder** — #1 (ATTRIBUTION mode), #10 (topic-anchored selection),
  #15 (synonym probes).
- **Generator** — #2 (priority + list-floor), #5 (in-text date),
  **C** (tree-grouped evidence), #9 (specificity vote),
  #12 (NAME / VERB / SAY-ABOUT-TOPIC).
- **Verifier** — #6a (3 new failure modes), #11 (conservativeness +
  evidence-binding + `cite_memory_id` guard).

Latest focused 16-Q bench (the hardest previously-wrong cluster):
**9 of 16 recovered (56.2%)**. Full 81-Q re-bench is running in the
background with all 16 fixes active (re-ingest in progress); overall
score pending.

v0.3 (entity index — Mem0-style) is **shipped**: `extract()` tags entities
on every memory, `answer()` narrows recall by entity-id JOIN before vec/BM25
fusion, and the `entity_edge` co-occurrence graph supports optional 1-hop
expansion. License: Apache 2.0.
See [`PLAN.md`](PLAN.md) for milestone history and v0.3 spec, and
[`docs/decisions/`](docs/decisions/) for ADRs.

## Architecture (locked, see PLAN.md for full reasoning)

| Layer | Decision |
| --- | --- |
| **Implementation** | **Python** at `memgc-py/`. Install: `uv add memgc`. Public surface: 5 methods. `mc.answer()` is the PRISM agentic spearhead — returns `Answer` dataclass (text + memories + tokens + elapsed_s). |
| **LLM strategy** | BYO via `LlmClient` Protocol. Pre-built client: `AzureOpenAIClient` (default). Lazy-loads from `.env` at the repo root if not provided. |
| **Embedder** | `text-embedding-3-large` (3072-d) via Azure OpenAI by default. |
| **Reranker** | `cross-encoder/ms-marco-MiniLM-L-12-v2` via sentence-transformers. ON by default in `answer()`. |
| **Storage tiers** | Tier 1: sqlite-vec + FTS5 (default, ships today, ~500K memories). Tier 2: Postgres + pgvector + tsvector (v0.4, 1M-100M memories, with `memgc_` table prefix). Tier 3: Qdrant / Pinecone / Weaviate via `Storage` Protocol (v0.4 + community). |
| **Memory model** | Two dataclasses + one return value: `Memory` (atomic, persisted), `Answer` (return of `answer()`, never persisted). `consolidate()` returns a YAML `str` (an "AgentState snapshot" conceptually, but no dataclass — the YAML is the contract). |
| **Tokenization** | `tiktoken` (Python). |
| **Entity index (v0.3)** | spaCy-equivalent regex extractor (Mem0 deny-lists ported). Tables `entity` + `memory_entity` + `entity_edge` (HyperRAG co-occurrence). Auto-migrate on `MemGC.open()`. |

## Commands (Python — active)

```bash
cd memgc-py

# Install (use uv only — pip is FORBIDDEN per global rule)
uv sync

# Tests
uv run pytest
uv run pytest tests/test_prism.py     # one suite

# Lint + type-check
uv run ruff check
uv run mypy src/memgc

# LoCoMo bench (full 81 Qs, ~70 min on Azure GPT-5.5)
uv run python examples/locomo_conv1.py --skip-ingest --verbose

# LoCoMo bench (single category, ~15-25 min)
uv run python examples/locomo_conv1.py --category multi-hop --skip-ingest --verbose
uv run python examples/locomo_conv1.py --category temporal --skip-ingest --verbose
uv run python examples/locomo_conv1.py --category single-hop --skip-ingest --verbose

# Re-run specific Qids
uv run python examples/locomo_conv1.py --qids 6,11,40,41 --skip-ingest --verbose
```

## Workspace layout

```
memgc/
├── PLAN.md                          # source of truth for milestones + decisions
├── README.md                        # public positioning + cache-trap section
├── RALPH_PROMPT.md                  # phased bug-fix loop driver
├── .env                             # local secrets (Azure / OpenAI keys)
├── docs/
│   ├── images/                      # README assets
│   ├── decisions/                   # ADRs for substantive decisions
│   └── logs/                        # bench run reports
└── memgc-py/                        # Python agentic implementation
    ├── pyproject.toml               # uv-managed
    ├── src/memgc/                   # importable: `from memgc import MemGC, Answer, Memory`
    │   ├── memgc.py                 # main class — 5 public methods
    │   ├── schema.py                # Memory + Answer dataclasses
    │   ├── storage.py               # sqlite-vec + FTS5 + entity/edge tables
    │   ├── extract.py               # LLM atomicize + dedup + entity tag
    │   ├── consolidate.py           # YAML AgentState snapshot
    │   ├── dreaming.py                 # decay-based GC
    │   ├── entity.py                # regex entity extractor (Mem0 port)
    │   ├── rerank.py                # cross-encoder reranker
    │   ├── agent/
    │   │   ├── prism.py             # PRISM agent loop
    │   │   └── prompts.py           # Analyzer/Selector/Adder/Generator/Verifier
    │   ├── llm/azure_openai.py      # default LLM client
    │   └── embedding/openai.py      # text-embedding-3-large
    ├── tests/                       # 42 tests, mypy strict clean, ruff clean
    └── examples/locomo_conv1.py     # bench: tokens + latency + per-Q table
```
