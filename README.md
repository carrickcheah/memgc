# AgentGC

**AgentGC gives your AI agent a memory — without taking your data or breaking your budget.**

> **AgentGC:** *"We only fix one problem — mathematically pruning agent context so they don't hallucinate or bankrupt you."*

AgentGC is a stateless memory layer for AI agents. You bring your own database (Postgres, S3, SQLite, anything). AgentGC provides the intelligence: what to remember, how to retrieve it, and when to forget.

- 🔓 **Stateless by design** — we never store your data. You keep full control.
- ⚡ **Blazing fast** — core written in Rust 1.95.0 (edition 2024), with Python and TypeScript bindings.
- 💸 **10× cheaper** — no storage costs, no vendor lock-in. Pay only for the memory logic.
- 🏠 **Local-first friendly** — use SQLite for testing, then plug in your production Postgres.

---

## The Problem We Solve

> Sticking an agent on a vector DB gives you **search**, not memory.
> AgentGC gives you **extract, retrieve, forget** — inside your own database.

Most "memory" solutions are just vector search wrappers. They miss:

- Intelligent extraction of what matters
- Deduplication and consolidation
- Forgetting old or irrelevant facts
- Full data ownership
- **Injection-safe by default** — hostile user content stays data, never instructions, even when round-tripped through `consolidate()`
- **Recall-aware retrieval** — every `retrieve()` records frequency and recency signals so the sweep makes principled keep/drop decisions
- **Curation, not just compression** — `gc.sweep()` scores every memory on six signals (frequency, relevance, diversity, recency, consolidation, conceptual) instead of treating them all as equally collectable
- **Calibrated decay** — half-life-based forgetting with documented defaults (14-day half-life, six tunable weights), no magic numbers
- **Dedup-correct writes** — `extract()` short-circuits on identical content in the same scope; storage doesn't accumulate verbatim clones
- **Resilient to oversized inputs** — `consolidate()` middle-truncates payloads above 50k tokens before the LLM call; failed-retry cost replaced with graceful degradation
- **Auditable memory** — every row carries `status` and `version`; updates archive-not-delete and `gc.history(lineage_id)` returns the full chain — compliance and rollback for free

AgentGC solves all of that.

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

**How AgentGC fixes it.**
AgentGC doesn't try to make the cache smarter — it makes the *content* denser. Instead of a 1,000-line log that the model has to re-read every time the cache breaks, AgentGC squashes it down to **3 distilled lines**.

Even when the cache inevitably breaks, re-reading 3 lines is instant and costs almost nothing. Caching optimizes *storage* of the past; AgentGC optimizes the *signal-to-noise ratio* in the present.

---

## Built for Production Agents

> *"Is this a feature, or is it a company?"*

It feels like "just one problem" because the solution is elegant and focused. But in infrastructure software, solving one technical bottleneck perfectly is exactly how category-defining companies get built.

### Who AgentGC is for

**Not** the hobbyist building a chatbot that talks to a user five times a day. That person doesn't have a problem worth paying for.

**Yes** the teams building **autonomous agents** — coding agents like Devin, AI customer-service workers, agentic RAG over enterprise data, autonomous research workflows. These agents run in *loops*: a single task can mean 500 reasoning steps, 50 file reads, 200 API calls.

Without context pruning, the prompt inflates so fast that **it costs $5.00 in LLM fees to solve a $1.00 task**. The unit economics of the product break. The business model of autonomous agents simply doesn't work without aggressive, mathematically correct context management.

AgentGC is the infrastructure that makes deploying autonomous agents in production *profitable*.

### The playbook — do one thing, be the core

The most valuable developer-infrastructure companies of the last decade all started by solving exactly one problem:

| Company | "We only fix one problem…" | What it became |
| --- | --- | --- |
| **Stripe** | *7 lines of code to accept a credit card.* | $65B payments platform |
| **Pinecone** | *Search arrays of floating-point numbers really fast.* | $750M vector-DB platform |
| **AgentGC** | *Mathematically prune agent context so they don't hallucinate or bankrupt you.* | The memory layer for production agents |

Solving the hardest bottleneck in the AI agent stack is how you become an indispensable part of every team's infrastructure.

### The wedge

`uv add agentgc` is the wedge. The pruning algorithm is what gets developers to install — it saves them immediate, measurable money on every agent run.

Once AgentGC sits between an agent and its storage, the natural expansion path opens:

- **Global memory sharing** — synchronized memory across fleets of agents collaborating on the same task
- **Memory observability** — dashboards showing what agents remember, forget, and disagree about
- **Semantic analytics** — query millions of pruned memories to surface what users actually ask your AI

The pruning algorithm gets us in the door. The memory platform is what gets built once we're there.

---

## Core Functions (Three Primitives)

```python
from agentgc import AgentGC

gc = AgentGC(storage=your_db_adapter)   # you bring the storage

# 1. Extract: decide what to remember
gc.extract("User said they love dark mode and hate popups", scope="user_123")

# 2. Retrieve: get relevant memories for a query
memories = gc.retrieve("UI preferences", scope="user_123")

# 3. Consolidate: deduplicate, merge, and forget
gc.consolidate(scope="user_123")
```

That's it. You plug in your storage (Postgres, SQLite, S3, …) and AgentGC handles the memory logic.

---

## Architecture

```text
┌─────────────────────────────────────────────┐
│  TypeScript / Python Bindings (Open Source) │
│         ↓ FFI (uniffi-rs)                   │
├─────────────────────────────────────────────┤
│  Rust Core Engine (Closed Source Binary)    │
│  - Extraction (LLM prompt engineering)      │
│  - Hybrid retrieval (BM25 + vector)         │
│  - Consolidation & GC strategies            │
│  - Storage trait (your DB via callbacks)    │
└─────────────────────────────────────────────┘
```

- **Closed Rust core** — high performance, memory safe, and protects our proprietary algorithms.
- **Open bindings** — Python (PyPI) and TypeScript (npm), with fully open adapters for Postgres, SQLite, and S3.
- **No telemetry, no cloud dependency** — local mode works completely offline.

---

## Storage: You Bring Your Own

AgentGC never persists your data. You provide a storage adapter that implements a simple `put` / `query` interface.

| Storage Type           | Use Case                                          | Supported            |
| ---------------------- | ------------------------------------------------- | -------------------- |
| SQLite                 | Local testing, edge deployment, hobby projects    | ✅ (free)            |
| PostgreSQL + pgvector  | Production, high concurrency, vector search       | ✅ (Pro / Enterprise)|
| S3 / R2                | Object storage for long-term memory archives      | ✅ (Enterprise)      |
| Any custom DB          | Implement the trait yourself                      | ✅ (all tiers)       |

For local testing, AgentGC includes a SQLite adapter — zero config. When you go to production, swap in your Postgres URL:

```python
# Local test
gc = AgentGC(storage="sqlite:///test.db")

# Production with your own Postgres
gc = AgentGC(storage="postgresql://user:pass@your-db/agent_mem")
```

---

## Storage Adapter Interface

AgentGC is **storage-agnostic**. We don't hardcode support for every database. Instead, we provide a clean `Storage` trait (in the Rust core) and reference implementations for **SQLite** and **PostgreSQL + pgvector**. You can use any other database by implementing this simple interface.

### The Storage Trait (Rust core)

```rust
pub trait Storage: Send + Sync {
    /// Store a memory (insert or update)
    fn save(&self, memory: Memory) -> Result<()>;

    /// Query memories matching a scope + optional filters
    fn query(&self, query: &Query) -> Result<Vec<Memory>>;

    /// Delete a specific memory by ID
    fn delete(&self, id: &str) -> Result<()>;

    /// Optional: batch operations for performance
    fn batch_save(&self, memories: Vec<Memory>) -> Result<()> { ... }
    fn batch_delete(&self, ids: Vec<String>) -> Result<()> { ... }
}

pub struct Query {
    pub scope: String,            // e.g., "user:123", "org:acme"
    pub limit: usize,             // max results
    pub offset: usize,            // pagination
    pub filter: Option<Filter>,   // equality / range / tag match
    pub vector: Option<Vec<f32>>, // optional embedding for semantic search
}
```

### What You Need to Implement

At minimum, a storage backend must:

- Store `Memory` objects (which contain `id`, `content`, `scope`, `tags`, `timestamp`, `importance`, and optional `embedding`)
- Support query by scope (exact match) plus optional tag filtering
- Support pagination (`limit` / `offset`)
- Optionally support vector similarity search (if you want semantic retrieval)

You can implement this trait in Rust (using the core directly) or in Python / TypeScript via the bindings, which expose the same interface as a class with async methods.

### Included Open-Source Adapters (Reference)

| Storage                | Language               | Features                                                                          | When to Use                                          |
| ---------------------- | ---------------------- | --------------------------------------------------------------------------------- | ---------------------------------------------------- |
| SQLite                 | Rust (via `rusqlite`)  | Local file, no network, JSON fields, optional vector via `sqlite-vss` / `libsql`  | Local testing, edge deployment, hobby projects       |
| PostgreSQL + pgvector  | Rust (via `sqlx`)      | Full SQL, ACID, indexes, vector search, concurrent access                         | Production, high concurrency, complex queries        |

Both adapters are open source (MIT) and serve as reference implementations — copy, modify, or extend them.

### How to Use a Custom Database (Example: MongoDB)

If you want to use MongoDB, you have three options.

**Option 1 — Write a Rust adapter** (most performant):

```rust
struct MongoStorage { collection: mongodb::Collection<Memory> }

impl Storage for MongoStorage { /* implement required methods */ }

let gc = AgentGC::new(MongoStorage::new(...));
```

**Option 2 — Write a Python adapter** (using the bindings):

```python
from agentgc import AgentGC, Storage, Memory, Query

class MongoStorage(Storage):
    async def save(self, memory: Memory) -> None:
        # your MongoDB code here
        ...

    async def query(self, query: Query) -> list[Memory]:
        # your query logic
        ...

gc = AgentGC(storage=MongoStorage())
```

**Option 3 — Use the HTTP API mode** (AgentGC Cloud or self-hosted): you don't implement any adapter — just point to your database URL.

### What About Vector Search?

If your database supports vector similarity (PostgreSQL + pgvector, SQLite + libsql, MongoDB Atlas, Pinecone, etc.), implement the `vector` field on `Query` and return results ordered by similarity.

If not, AgentGC falls back to keyword/tag filtering (exact matches). You still get most of the memory functionality, just without semantic retrieval.

### Why This Approach?

- **No vendor lock-in** — switch from SQLite to Postgres to S3 to MongoDB without changing your application code, only the storage adapter.
- **Transparent** — you control where your data lives, how it's indexed, and how it's backed up.
- **Lightweight core** — AgentGC doesn't need to know about every database on earth. We focus on the memory logic; you focus on your infrastructure.

> AgentGC gives you the memory algorithms. **You bring the database — any database.**

---

## Pricing

We follow the Qdrant model: **local is 100% free, forever.**

| Tier                  | Price                  | Description                                                                                                |
| --------------------- | ---------------------- | ---------------------------------------------------------------------------------------------------------- |
| **Local (Open Core)** | Free                   | Full Rust engine, unlimited tokens, SQLite + Postgres (single user), local Web UI (read-only). No artificial limits. |
| **Cloud API**         | $0.0005/op or $49/mo   | Managed API — you still bring your storage. Auto-scaling, dashboard, team access.                          |
| **Enterprise Local**  | $500/mo/team           | Local + SSO, audit logs, multi-environment management, support contract, source-code-escrow option.        |

No token caps. No "pay per storage". You only pay for the memory intelligence or managed convenience.

---

## Comparison

| Feature                              | AgentGC                | Mem0          | Zep           | MemPalace             |
| ------------------------------------ | ---------------------- | ------------- | ------------- | --------------------- |
| Stateless (BYO storage)              | ✅                     | ❌            | ❌            | ❌                    |
| Extract + consolidate + forget       | ✅                     | Partial       | ✅            | ❌ (verbatim only)    |
| Local-first free tier                | ✅ (full features)     | Limited       | Limited       | ✅                    |
| Rust core / multi-language bindings  | ✅                     | ❌ (Python)   | ❌ (Go)       | ❌ (Python)           |
| Cloud managed option                 | ✅                     | ✅            | ✅            | ❌                    |
| Your data, your control              | ✅                     | ❌            | ❌            | ✅ (but local only)   |

---

## Quick Start

### Installation

```bash
# Python (uv — recommended)
uv add agentgc

# TypeScript
npm install agentgc
```

### Minimal Example (Python)

```python
from agentgc import AgentGC

# Use SQLite for local testing
gc = AgentGC(storage="sqlite:///memories.db")

# Extract a memory from a conversation
gc.extract(
    message="My name is Alice and I'm a data scientist at Acme Corp.",
    scope="user:alice",
)

# Later, retrieve relevant memories
results = gc.retrieve(
    query="What does the user do for work?",
    scope="user:alice",
)
print(results)  # ["Alice is a data scientist at Acme Corp."]

# Optional: run consolidation to deduplicate / forget
gc.consolidate(scope="user:alice")
```

### Running the Local Web UI (Free)

```bash
agentgc ui --port 7676
# Opens http://localhost:7676 — visualize memory graph, inspect scopes
```

---

## Roadmap

- [x] Concept & design
- [ ] Rust core (closed source) — extraction, retrieval, GC
- [ ] Python bindings (open) — PyPI package
- [ ] TypeScript bindings (open) — npm package
- [ ] Storage adapters: SQLite, Postgres, S3
- [ ] Local Web UI (read-only)
- [ ] Cloud API tier
- [ ] Enterprise local (SSO, audit logs)

---

## License

- **Bindings, adapters, examples:** MIT (open source)
- **Rust core engine:** closed source / proprietary — available as a pre-compiled binary in the free local tier; source available under Enterprise license.

See [LICENSE](./LICENSE) for details.

---

## Community & Support

- [Discord](#) — chat with us
- [GitHub Discussions](#) — feature requests
- [Twitter](#) — announcements

---

## Built for Developers Who Care About Data Ownership

> *"Memory that stays with you."*

AgentGC is not another hosted memory service. It's a lightweight, stateless library that puts you back in control. Your data, your storage, your infrastructure — our algorithms.

⭐ **Star us on GitHub** — and never give your users' data to a third party again.

[GitHub](#) · [Docs](#) · [Report Bug](#)
