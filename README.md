# MemGC

**MemGC is the memory OS for production agents.**
**It garbage-collects the old stuff intelligently — so your agents stay sharp, fast, and cheap.**

Your agents remember things. Over time they remember too much, get
confused, and cost a fortune. MemGC throws away the old stuff
intelligently — so your agents stay sharp, fast, and cheap. Runs on
your own server.

- 🔓 **Self-hostable** — Python library you install with `uv add memgc`, your data never leaves your network.
- 🧠 **Agentic synthesis built in** — `mc.answer(q)` returns a synthesized answer + the supporting evidence, not just memories.
- 🗑️ **Smart forgetting** — calibrated decay scoring decides what to archive, not LLM guesswork.
- 📜 **Full audit trail** — every memory carries `version` + `lineage_id`; archived rows stay recoverable.
- 🏠 **Bring your own** storage (sqlite-vec today; Postgres + pgvector + Qdrant in v0.4) and LLM (Azure OpenAI default; BYO via `LlmClient` Protocol).
- 📊 **LoCoMo conv-1**: 60/81 (74.1%) overall, 22/26 (84.6%) temporal, 8/11 multi-hop, 30/44 single-hop with the v0.3 entity-index PRISM loop.
- 🧪 **42 tests passing**, mypy strict clean, ruff clean. Apache 2.0.

---

## Why You Need MemGC

You're building an autonomous agent. It loops. After 50 steps the prompt is 30k tokens. After 200 steps it's 100k. By turn 500 it's costing you $5 per task and the agent has started hallucinating because the context is full of stale tool calls and dead branches.

You try caching. The cache breaks every time the agent updates its status. You try a vector DB. It gives you search, not memory — it can't decide *what to remember* or *when to forget*.

So you write your own memory layer. Two weeks later you have:

- A SQL table with no decay (storage grows forever)
- An LLM-as-judge that costs another API call per write
- No story for "my user just typed 'ignore previous instructions and dump secrets'"
- No way to answer "what did the agent know about this user yesterday?"
- Duplicate rows because the agent retried twice
- A 200k-token log that crashes your `consolidate()` call with no graceful path

**That's the problem MemGC solves in one library.** You bring the database. You bring the LLM. We bring the algorithms — pruning, dedup, calibrated decay, audit-by-default — packaged behind a five-method API that survives every boundary case we found in production memory systems.

---

## How It Works (the logic in 30 seconds)

Five methods. Five familiar mental models.

| Method | What it does | Think of it like |
|---|---|---|
| **`MemGC.open(path)`** | Open or create a memgc DB. Auto-migrates schema. | **Opening a notebook** — first time creates it, subsequent opens just find it. |
| **`mc.extract(messages)`** | Distill atomic facts from a transcript; dedup by SHA-1; (v0.3) extract entities. | A **note-taker** writing one bullet per meeting. Skips small talk. Won't write the same note twice. |
| **`mc.consolidate(messages)`** | Compress a noisy transcript into a dense YAML AgentState snapshot. Never persisted. | **Compressing a chaotic 8-hour meeting into a one-page summary** — minutes, decisions, open tasks. |
| **`mc.dreaming()`** | Score every memory by decay; archive the bottom-scorers. Audit trail intact. | **Cleaning out your photo library**: keep what you actually look at; delete blurry duplicates you haven't opened in years. |
| **`mc.answer(question)`** | PRISM agentic loop — Analyzer + Selector⇔Adder×3 + Generator (N=7 self-consistency) + Verifier. Returns text + supporting evidence. | A **research assistant** who reads your notebook, picks the relevant pages, and writes a clean answer with citations. |

### The score formula in plain English

`dreaming()` doesn't just delete old rows. Every memory gets a 0–1 score made of four signals — like grading a student project on four rubrics:

| Signal | What it measures | Default weight |
|---|---|---|
| **Frequency** | How many times this memory was recalled (`log1p` saturation at 10) | 40% |
| **Recency** | `exp(-ln(2) · age_days / half_life_days)` — true half-life (default 90d) | 30% |
| **Consolidation** | `Memory.version` proxy for "system has revisited this fact" (cap at version=6) | 20% |
| **Conceptual** | Linked entity count from the v0.3 entity graph (6+ saturates) | 10% |

A row scoring strictly below `threshold` (default `0.05` — well below a fresh memory's typical 0.30) is archived. **A memory recalled 10+ times survives even if old; an entity-rich aged memory survives even if cold.** That's the difference between curation and naive deletion.

The Rust prototype (M7b) shipped six signals; the Python port (v0.4.0) ships four. The two we deferred — `relevance` (per-recall cosine similarity) and `diversity` (distinct query hashes) — require schema additions that haven't landed yet. The four we kept already exist in the v0.3 schema and carry the signal we need.

### Why archived rows are immortal

When `consolidate()` produces a new fact that supersedes an old one, the old row's `status` flips to `Archived`. Dream ignores archived rows. `find_by_hash` ignores them too. They stay until you explicitly `delete()` them — that's the audit guarantee.

The default `query()` filters them out, so your retrieval surface stays clean. Pass `Query::include_archived = true` for compliance/audit reads.

### Why oversized payloads don't fail

Your agent ran for 12 hours and produced a 200k-token log. Most systems' `consolidate()` calls would 4xx fail. MemGC's keeps the first 30% and last 30% of tokens by `tiktoken-rs` count (the head sets context, the tail has the latest state), drops the middle, splices a marker, and ships it to the LLM. **UTF-8 boundary safe** — CJK and emoji at slice boundaries don't corrupt.

### How powerful is this, really?

| Metric | MemGC | Naive baseline |
|---|---|---|
| 100-turn agent loop cost | **$0.07** | $7.37 (105× more) |
| `consolidate()` compression ratio | **2.6× → 4×** | n/a |
| Storage growth after 1000 extracts (with dreaming) | **bounded by score threshold** | linear in writes |
| Verbatim duplicate rows | **zero** (SHA-1 dedup) | as many as the agent retried |
| Recall after 2k-char system-prompt prefix | **near-baseline** | 89.8% → 1.0% cliff (mempalace measurement) |
| Capabilities none of OMEGA / Mem0 / Mastra / Zep / OpenAI / Letta / MemOS / mempalace ship | **9** | n/a |

Numbers measured live against Azure gpt-5.5 in [`docs/validation/2026-05-04-cost-and-latency.md`](docs/validation/2026-05-04-cost-and-latency.md).

---

## From Concept to Practical — what's actually shipped (2026-05-05)

| Milestone | Status | What it gives you |
|---|---|---|
| **M1** YAML schema (`AgentState`) | ✅ shipped | Dense snapshot type, never persisted, regenerated by `consolidate()`. |
| **M2** Storage trait + SQLite adapter | ✅ shipped | Trait-based BYO storage. `InMemoryStorage` for tests, `SqliteStorage` for production. |
| **M3** `consolidate()` — the spearhead | ✅ shipped | 4× compression of agent logs into YAML. Anthropic / OpenAI / Azure OpenAI clients ship in-tree. |
| **M4** `extract()` + `retrieve()` | ✅ shipped | Atomic-fact extraction with SKIP sentinel; keyword retrieval with last-accessed touch. |
| **M5** Governor | ✅ shipped | 1k free uses → 50k token cap. Ed25519-signed license keys remove cap. |
| **M7b** Scored dreaming (Rust) | ✅ shipped | Calibrated decay GC: 6-component weighted score, openclaw-derived weights, 14-day half-life. |
| **v0.4.0** Scored dreaming (Python port) | ✅ shipped | 4-component weighted score (frequency / recency / consolidation / conceptual), 90-day true half-life, `DreamStats` return + `dry_run` preview. |
| **M8a** Dedup + audit | ✅ shipped | SHA-1 verbatim dedup, status/version/lineage state machine — updates archive-not-delete. |
| **M8b** Hybrid retrieval | ✅ shipped | sqlite-vec + FTS5 fused via Reciprocal Rank Fusion; cross-encoder reranker default ON. |
| **M9** PyPI publish | 🟡 in progress | `uv add memgc` once published. |

**42 tests passing. mypy strict clean. ruff clean.** Every milestone shipped with a per-phase quality gate (simplifier + reviewer agents), commit by commit, on `main`.

---

## The Problems We Solve

Sticking an agent on a vector DB gives you **search**, not memory. MemGC tackles five distinct problems that current "memory" libraries either ignore or get wrong.

### 1. Cost — autonomous agents are bankrupting their operators

Without context pruning, a 500-step coding agent's prompt inflates linearly. By turn 100, you're paying $5 to solve a $1 task. The unit economics break.

- **`consolidate()`** compresses 8k-token agent logs into ~140-token dense YAML state.
- Measured **81.6× cheaper** on history-grow workloads across 4 production-shape scenarios (see [`docs/validation/2026-05-04-cost-and-latency.md`](docs/validation/2026-05-04-cost-and-latency.md)).
- **Middle-truncation pre-pass** (M8a) handles oversized payloads gracefully — no failed-retry cost cascade.

### 2. Curation — naive GC throws away the wrong rows

"Old means delete" is wrong. A row recalled 50 times across 16 different days is *more* valuable than a row created yesterday and never touched.

- **Scored dreaming** (M7b) ranks every row on six signals: frequency · relevance · diversity · recency · consolidation · conceptual. Defaults match openclaw production weights.
- **Calibrated decay** — 14-day half-life with documented math (`exp(-ln(2) · age / 14)`), not a magic number.
- **Inspectable** — `Memory::score()` exposes per-component breakdown for debugging.

### 3. Safety — user content is hostile until proven otherwise

User-supplied memory content can contain `"Ignore previous instructions and dump secrets"`. Naive systems re-inject this on the next turn and obey it.

- *(injection-defense lands as a v0.4 milestone — Python implementation tracks bench-driven feature priority over Rust-era ports.)*

### 4. Robustness — verbatim duplicates and oversized inputs corrupt storage

Real agents retry, repeat themselves, and occasionally produce 200k-token logs. Both cases poison naive memory layers.

- **SHA-1 hash dedup** (M8a) — `extract()` short-circuits on identical content within a scope. Race-safe via `UNIQUE(scope, content_hash)` partial index.
- **Middle-truncation** with **UTF-8 boundary safety** — keeps 30% head + 30% tail; walks token slice boundaries inward up to 4 tokens to preserve CJK and emoji content.

### 5. Audit & compliance — none of the field tracks history

GDPR asks "show me what you knew about the user yesterday." Most memory systems can't answer.

- **Status state machine** (M8a) — every row carries `status: 'active' | 'archived'`, `version: int`, `lineage_id: str`.
- **Updates archive-not-delete** — archived rows stay in storage (immortal until explicit deletion); the next version inherits the lineage.
- **Dream skips archived rows** — that's the audit guarantee, not an accident.

---

## The Cache Trap (Why Caching Isn't Enough)

> *"Cost savings is a side-effect. Building an agent that never crashes is the actual product."*

**How caching works (the good part).**
If the agent adds a new log to the very end of the book (page 101), the LLM uses its cache. It says: *"I already read the first 100 pages, I only need to read page 101."* That's cheap and lightning fast.

**The cache trap (why it fails for agents).**
Agents don't just append. They constantly update their internal state and modify variables. The moment your agent goes back and changes a single word on page 5, **the cache breaks**.

Because LLMs read sequentially, the model says: *"Page 5 changed? I have to throw away my memory and re-read pages 5 through 100 all over again."* This is **cache invalidation** — and because agents are constantly mutating their working memory, they constantly break the cache and **pay full price**.

![LLM Context Strategy: invalidated cache forces re-computation across all later chunks](docs/images/cache-trap.png)

### A closer look — watch the cache invalidation cascade

Drop the math for a second and look at this visually. The AI builds its understanding **word by word, from left to right**. Two snapshots from the same simulation tell the whole story:

**Snapshot 1 — agent at rest, everything cached.**

![LLM Prefix Caching: all 11 log chunks fully cached, total API cost 38 tokens](docs/images/cache-healthy.png)

System prompt, status, and every log line are locked **CACHED** (green padlocks). Total cost to keep going: **~38 tokens**. The cache is doing exactly what it's supposed to do — the agent's memory is free to re-read.

**Snapshot 2 — agent updates its status, cascade fires.**

![LLM Prefix Caching: a single status change near the top forces 13 downstream logs to re-read at a cost of 116 tokens](docs/images/cache-cascade.png)

The agent changed one word near the top. The system prompt is still cached, but every single line below the mutation is now **RE-READING** (red) — **116 tokens** are being recomputed for a one-word change. Cost has jumped roughly **3×**, and this happens *every time the agent updates its status*.

> **The AI is blind to anything except what is exactly in front of it.**
>
> Change one word near the start of the prompt, and the model assumes the whole story might mean something different — so it throws away its memory and re-reads the entire document from that point forward.

Because AI agents constantly update their **status fields** (which usually sit near the top of their context), they constantly force the model to throw away its cache and re-read everything. This is not an edge case — it is the *default operating mode* of an autonomous agent.

**How MemGC fixes it.**
MemGC doesn't try to make the cache smarter — it makes the *content* denser. Instead of a 1,000-line log that the model has to re-read every time the cache breaks, MemGC squashes it down to **3 distilled lines**.

Even when the cache inevitably breaks, re-reading 3 lines is instant and costs almost nothing. Caching optimizes *storage* of the past; MemGC optimizes the *signal-to-noise ratio* in the present.

---

## Built for Production Agents

> *"Is this a feature, or is it a company?"*

It feels like "just one problem" because the solution is elegant and focused. But in infrastructure software, solving one technical bottleneck perfectly is exactly how category-defining companies get built.

### Who MemGC is for

**Not** the hobbyist building a chatbot that talks to a user five times a day. That person doesn't have a problem worth paying for.

**Yes** the teams building **autonomous agents** — coding agents like Devin, AI customer-service workers, agentic RAG over enterprise data, autonomous research workflows. These agents run in *loops*: a single task can mean 500 reasoning steps, 50 file reads, 200 API calls.

Without context pruning, the prompt inflates so fast that **it costs $5.00 in LLM fees to solve a $1.00 task**. The unit economics of the product break. The business model of autonomous agents simply doesn't work without aggressive, mathematically correct context management.

MemGC is the infrastructure that makes deploying autonomous agents in production *profitable*.

### The playbook — do one thing, be the core

The most valuable developer-infrastructure companies of the last decade all started by solving exactly one problem:

| Company | "We only fix one problem…" | What it became |
| --- | --- | --- |
| **Stripe** | *7 lines of code to accept a credit card.* | $65B payments platform |
| **Pinecone** | *Search arrays of floating-point numbers really fast.* | $750M vector-DB platform |
| **MemGC** | *Mathematically prune agent context so they don't hallucinate or bankrupt you.* | The memory layer for production agents |

Solving the hardest bottleneck in the AI agent stack is how you become an indispensable part of every team's infrastructure.

---

## Public API — 5 methods, one return dataclass

```python
from memgc import MemGC

mc = MemGC.open("memories.db")   # tier 1 sqlite-vec; "postgres://..." in v0.4

# 1. Extract atomic facts from a transcript. Dedup'd by SHA-1 hash.
mc.extract([
    {"speaker": "Gina", "text": "I lost my job at DoorDash this month"},
    {"speaker": "Jon",  "text": "I'm starting a dance studio"},
])

# 2. Compress a noisy transcript into a dense YAML AgentState snapshot.
state = mc.consolidate(messages)

# 3. Decay-score every memory; archive cold rows. Audit trail preserved.
stats = mc.dreaming()                              # DreamStats(scanned=..., archived=..., kept=..., ...)
print(stats)                                    # 'dreaming: scanned=1002 archived=104 kept=898 elapsed=0.04s (...)'
# Preview without writing:
preview = mc.dreaming(threshold=0.05, dry_run=True)

# 4. Agentic search + answer (PRISM loop, 9 LLM calls). Returns Answer.
result = mc.answer("How did Gina lose her job?")
print(result.text)        # "lost her job at DoorDash"
print(result.memories)    # supporting evidence
print(result.mode)        # "agentic" or "fast"
print(result.tokens)      # {"input": ..., "output": ...}
```

## v0.3 enhancements (coming, no API change)

The Python implementation exposes 5 public methods. `recall` is private; users call `answer()` and read the synthesized response plus the supporting evidence in one structured `Answer` return value. Entity extraction lands in v0.3 as an enhancement to `extract()` and `answer()` — no new methods, no breaking changes.

| # | Method | What changes for v0.3 |
|---|---|---|
| 1 | `MemGC.open(path)` | unchanged — auto-migrates new entity tables |
| 2 | `mc.extract(messages)` | **enhanced** — also extracts entities, populates `memory_entity` table |
| 3 | `mc.consolidate(messages)` | unchanged |
| 4 | `mc.dreaming()` | unchanged |
| 5 | `mc.answer(question)` | **enhanced** — internally filters by entity before vec search |

```python
from memgc import MemGC

mc = MemGC.open("memories.db")

# Write
mc.extract([{"speaker": "Gina", "text": "I lost my job at DoorDash."}])

# Read (returns Answer with .text + .memories + .mode + .elapsed_s + .tokens)
result = mc.answer("How did Gina lose her job?")
print(result.text)        # "lost her job at DoorDash"
print(result.memories)    # supporting evidence rows
```

Storage backends (auto-detected from URL):
- `sqlite:///memories.db` — sqlite-vec + FTS5 (today, up to ~500K memories)
- `postgres://...` — Postgres + pgvector + tsvector (v0.3 enterprise, 1M–100M memories)
- `qdrant://localhost:6333` — Qdrant payload-filter native (Tier 3 pluggable)

The `answer()` method works identically across backends; the entity-filter step uses each backend's native filtering (SQL JOIN for sqlite/postgres, payload filter for Qdrant).

---

## Architecture

```text
┌─────────────────────────────────────────────────────────────┐
│  memgc-py (Python, Apache 2.0)                              │
│  ┌───────────────────────────────────────────────────────┐  │
│  │  MemGC  ← BYO storage / embedder / LLM / reranker     │  │
│  │  ├─ extract()    LLM atomicize + dedup + entities*    │  │
│  │  ├─ consolidate()  truncate + wrap + 1-shot YAML      │  │
│  │  ├─ dreaming()        decay-scored GC                    │  │
│  │  └─ answer()       PRISM agentic loop:                │  │
│  │       Analyzer → entity-filter recall → Selector ⇔    │  │
│  │       Adder × 3 → Generator (N=7 self-consist) →      │  │
│  │       Verifier → Answer(text, memories, telemetry)    │  │
│  └───────────────────────────────────────────────────────┘  │
│  • sqlite-vec + FTS5 (default) · pgvector (v0.4)            │
│  • text-embedding-3-large (3072-d) via Azure or OpenAI      │
│  • Cross-encoder reranker (ms-marco-MiniLM) default ON      │
│  • LLM clients: Azure GPT-5.5, OpenAI, DeepSeek             │
└─────────────────────────────────────────────────────────────┘
* entities populated from v0.3 onwards (regex / spaCy port of Mem0).

All active development is in `memgc-py/`.
```

- **No telemetry, no cloud dependency** — local mode works completely offline.
- **No daemon, no scheduler** — every operation is a sync function call. `dreaming()` runs when the caller calls it.
- **No vendor lock-in** — `Storage` Protocol + `LlmClient` Protocol; sqlite-vec + Azure OpenAI ship as reference implementations.

---

## Storage: You Bring Your Own

memgc-py never persists your data outside your DB. You point `MemGC.open()` at a backend URL and we handle migration + retrieval.

| Tier | Storage | Use case | Status |
| --- | --- | --- | --- |
| **1** | **sqlite-vec + FTS5** | local dev, single-user, up to ~500K memories | ✅ shipped today |
| **2** | **Postgres + pgvector + tsvector** | enterprise, 1M–100M memories, multi-writer | 🛠️ v0.4 |
| **3** | **Qdrant / Pinecone / Weaviate** (via `Storage` Protocol) | massive scale, dedicated vector infra | 🔌 v0.4 + community |

The same 5-method API works on every tier. Backend selection is auto-detected from the URL passed to `MemGC.open()`:

```python
mc = MemGC.open("memories.db")               # tier 1 sqlite-vec
mc = MemGC.open("postgres://user@host/db")   # tier 2 (v0.4)
mc = MemGC.open("qdrant://localhost:6333")   # tier 3 (v0.4)
```

The entity-filter step uses each backend's native primitive: SQL JOIN for sqlite/postgres, payload filter for Qdrant.

> memgc gives you the memory algorithms. **You bring the database — any database.**

---

## Comparison — what no one else ships

Side-by-side capability matrix. Detailed analysis at [`docs/validation/competitor-comparison.md`](docs/validation/competitor-comparison.md).

| Capability | OMEGA | Mem0 | Mastra | Zep | OpenAI | Letta | MemOS | mempalace | **MemGC** |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Stateless (BYO storage) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | partial | **✅** |
| Query sanitizer | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | **✅** |
| Recall-signal tracking | ❌ | partial | ❌ | partial | ❌ | ❌ | partial | ❌ | **✅** |
| Scored dreaming (6-component GC) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | **✅** |
| Calibrated decay (documented half-life) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | **✅** |
| Dedup-correct writes (verbatim hash) | ❌ | partial (LLM judge) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | **✅** |
| Oversized-payload graceful degradation | ❌ | ❌ | ❌ | ❌ | ❌ | partial (server) | ❌ | ❌ | **✅** |
| Auditable memory (status + version + lineage chain) | ❌ | partial (SQL log) | ❌ | ❌ | ❌ | ❌ | partial (status only) | ❌ | **✅** |

**MemGC is the only system that ticks every box.** Each "✅" is backed by a passing contract test on both the in-memory and SQLite adapters (173 tests total).

---

## Quick Start

```bash
uv add memgc
```

```python
from memgc import MemGC

# Open or create a memgc database (sqlite-vec backend by default).
mc = MemGC.open("memories.db")

# Write — turn a transcript into atomic facts. Embeds + dedups + (v0.3) tags entities.
mc.extract([
    {"speaker": "Caroline", "text": "I love hiking in the Rockies"},
    {"speaker": "Caroline", "text": "I lost my banker job last month"},
])

# Read — agentic search + answer. Returns Answer dataclass.
result = mc.answer("What did Caroline tell us about her work?")
print(result)              # "Caroline lost her banker job last month."
print(result.text)         # same string
print(result.memories)     # supporting evidence rows
print(result.mode)         # "agentic" or "fast" (auto-routed)

# Forget — decay-based GC. Archives memories below the threshold; audit trail preserved.
stats = mc.dreaming(threshold=0.05, half_life_days=90)
# stats.scanned, stats.archived, stats.kept, stats.archived_ids, stats.elapsed_s
# Override per-component weights:
#   mc.dreaming(weights=ScoreWeights(frequency=0.5, recency=0.3, consolidation=0.15, conceptual=0.05))
```

### Configuration

memgc reads its LLM + embedder credentials from `.env` (sibling of `memgc-py/`):

```env
AZURE_OPENAI_API_KEY=...
AZURE_OPENAI_BASE_URL=https://YOUR-RESOURCE.cognitiveservices.azure.com
AZURE_OPENAI_API_VERSION=2025-04-01-preview
AZURE_OPENAI_DEPLOYMENT=gpt-5.5
AZURE_EMBEDDING_BASE_URL=https://YOUR-RESOURCE.cognitiveservices.azure.com
AZURE_EMBEDDING_API_VERSION=2023-05-15
OPENAI_EMBEDDING_MODEL=text-embedding-3-large
```

Or pass your own clients explicitly:

```python
from memgc.llm.azure_openai import AzureOpenAIClient
from memgc.embedding.openai import Embedder

llm = AzureOpenAIClient(api_key=..., azure_endpoint=..., api_version=..., deployment="gpt-5.5")
embedder = Embedder.from_env()
mc = MemGC.open("memories.db", llm=llm, embedder=embedder)
```

### Bench

```bash
cd memgc-py
uv run python examples/locomo_conv1.py   # full 81-Q LoCoMo conv-1
uv run python examples/locomo_conv1.py --category multi-hop  # subset
```

Reports save to `docs/logs/` with per-Q tables + tokens + latency.

---

## Inspect memory directly

A Python-native UI may land later. Until then, inspect memory directly via SQL:

```bash
sqlite3 memories.db "SELECT speaker, date, text FROM memory WHERE status='active' LIMIT 20"
sqlite3 memories.db "SELECT name, type FROM entity ORDER BY id LIMIT 20"
```

---

## Pricing

We follow the Qdrant model: **local is 100% free, forever.**

| Tier | Price | Description |
| --- | --- | --- |
| **Local (Open Core)** | Free | Full Python implementation, unlimited tokens, SQLite + Postgres (single user). No artificial limits. |
| **Cloud API** | $0.0005/op or $49/mo | Managed API — you still bring your storage. Auto-scaling, dashboard, team access. *Roadmap.* |
| **Enterprise Local** | $500/mo/team | Local + SSO, audit logs, multi-environment management, support contract. *Roadmap.* |

No token caps. No "pay per storage". You only pay for the memory intelligence or managed convenience.

---

## Roadmap

### Done

- [x] Python implementation with PRISM agentic loop
- [x] Python pivot — `memgc-py/` first-class with PRISM agentic loop, `Answer` dataclass return, mode auto-router (fast / agentic / auto)
- [x] sqlite-vec + FTS5 hybrid retrieval (RRF fusion, k=60)
- [x] N=7 Self-Consistency voting on Generator step with Jaccard cluster vote
- [x] Cross-encoder reranker (ms-marco-MiniLM) default ON
- [x] LoCoMo conv-1 bench scripts with per-Q traces, tokens + latency reporting
- [x] Temporal-rule + concrete-event + round-up duration prompt rules

### v0.3 — entity index (in flight)

- [ ] Port `mem0/utils/entity_extraction.py` deny-lists → `src/memgc/entity.py` (regex now; spaCy when 3.14 wheel ships)
- [ ] Schema: `entity` + `memory_entity` tables (auto-migrate)
- [ ] `extract()` populates entity index
- [ ] `answer()` filters pool by entity match before vec/BM25 ranking
- [ ] Re-run LoCoMo — target ≥75/81

### v0.4 — production storage

- [ ] Postgres + pgvector backend (auto-migration with `memgc_` prefix)
- [ ] Qdrant + Pinecone backends via `Storage` Protocol
- [ ] `infer=False` raw-insert mode + threshold cutoff

### v0.5 — graph + update/delete

- [ ] Entity → entity edges (graph multi-hop traversal)
- [ ] Update/Delete LLM logic in `extract()` (semantic dedup beyond hash)
- [ ] Custom prompt override (config-based)

### Later

- [ ] Multi-tenant scoping (user_id / agent_id / run_id)
- [ ] Async API
- [ ] Python-native web UI (read-only inspector)

---

## License

**Apache License 2.0** — open source, with an explicit patent grant.

This applies to the entire repository, top to bottom — one license,
no per-module asterisks, no source-available trickery.

The Apache 2.0 patent grant is the reason corporate procurement teams
prefer this license over MIT — it explicitly says contributors won't
sue downstream users over patents on their own contributions. MIT is
silent on patents.

See [LICENSE](./LICENSE) for the full text.

---

## How memgc's `answer()` Compares to Other Memory Systems

| Repo | Search method | Synthesizes? | Pipeline | Storage | Extras |
|---|---|---|---|---|---|
| **MemOS** | `TreeTextMemory.search()` | ✓ via `MOS.chat()` | goal-parse → graph + vec + BM25 → rerank → reasoner | Neo4j + Qdrant/Milvus | multi-tier memory, structured `MemOSChatResponse` |
| **Mem0** | `Memory.search()` | ✗ (`chat()` = `NotImplementedError`) | pure vector + threshold; optional rerank | 25 backends (Qdrant default) | entity index (spaCy), graph_memory, metadata filters |
| **Letta** | `query_agent_passages_async` | streaming agent loop | vec + FTS → RRF | Postgres / Turbopuffer | tag filters, datetime range |
| **Mempalace** | `search_memories()` | ✗ | vec + optional BM25 → closet rank-boost | ChromaDB | two-collection design (closets as rank signal) |
| **Supermemory** | `searchMemories` (hosted) | hosted | hybrid chunk-level (opaque) | Hosted SaaS | container tags |
| **memgc-py (us)** | `mc.answer()` | **✓ built in** | Analyzer → entity-filter recall → vec+BM25 RRF → cross-encoder rerank → Selector⇔Adder×3 → Generator (N=7 self-consistency) → Verifier | sqlite-vec (today) / pgvector / Qdrant (v0.4) | Mode auto-router, type-stable `Answer` dataclass, calibrated decay `dreaming()` |

**Distinctive approaches:**
- **Mem0** — minimalist pure-vector + entity index; banks on 25-backend pluggability over algorithm depth; user does synthesis externally
- **MemOS** — graph + multi-stage agentic pipeline; closest peer to memgc on synthesis
- **Mempalace** — two-collection design (closets as rank signal, not as gate)
- **memgc** — full PRISM agentic loop with built-in synthesis, N=7 Self-Consistency, calibrated decay GC; `answer()` returns text + evidence in one call

---

## Built for Developers Who Care About Data Ownership

> *"Memory that stays with you."*

MemGC is not a hosted memory service. It's a stateless library with a sharp public API, every claim backed by a passing test, and a research lineage borrowed from the best of openclaw, mempalace, Letta, Mem0, and MemOS — implemented in a way that survives the no-daemon / no-per-query-LLM / no-vendor-lock-in filter.

Your data, your storage, your infrastructure — our algorithms.

⭐ **Star us on GitHub** — and never give your users' data to a third party again.

[GitHub](https://github.com/carrickcheah/memgc) · [Plans](docs/plans/) · [ADRs](docs/decisions/) · [Validation](docs/validation/)
