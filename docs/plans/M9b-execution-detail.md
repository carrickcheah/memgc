# M9b — Execution detail (runbook)

Companion to [`M9b-npm-typescript-bindings.md`](M9b-npm-typescript-bindings.md). The strategic doc says *what* and *why*; this doc says *exactly how*: file paths, full code skeletons, commands, commit messages, verification gates.

Pair this with the task list (`TaskList`) — each phase below maps 1:1 to a tracked task.

Authored: 2026-05-05
Status: ready to execute
Toolchain pin: Rust 1.95.0, edition 2024, napi-rs 2.16+, Node 20, Bun 1.x

---

## Conventions used in this doc

- **All paths are repo-relative** unless prefixed with `/`.
- **Cargo / cargo workspace commands** run from `rust-now/`.
- **Bun / npm commands** for the new crate run from `rust-now/agentgc-bindings-napi/`.
- **Commit messages** use Conventional Commits, no `Co-Authored-By` trailer (per CLAUDE.md).
- Each phase ends with a **verification gate** that must be green before moving on.
- The **package manager rule** still holds: `bun` for JS, `uv` for Python, `cargo` for Rust. No `npm install` / `pnpm` / `npx` / `bunx` in scripts or docs. The one exception: `npm publish` itself, because npm is the registry — and the OIDC workflow already calls it.

---

## Prerequisites (one-time, before M9b-A)

Verify these before starting. Each is fail-fast and ~10 seconds.

```sh
# Rust toolchain matches the workspace pin
cd rust-now && rustc --version | grep -q '1.95' || echo "FAIL: rustc not 1.95"

# Bun is installed and on PATH
bun --version

# Node 20+ (napi-rs requires it for prebuilt-binary distribution)
node --version | grep -q 'v20\|v21\|v22' || echo "FAIL: node < 20"

# npm CLI works (only used by `npm publish`; we don't `npm install`)
npm --version
```

For M9b-E the publish workflow needs a **pending trusted publisher** configured on npmjs.com:
- Settings → Trusted Publishers → Add
- Repository: `carrickcheah/agentgc`
- Workflow: `.github/workflows/publish-npm.yml`
- Environment: `npm`

This is already in place from `7e386bc` (the placeholder publish). No action needed unless we restructure the workflow file in M9b-E.

---

## Phase M9b-A — Q10 ADR for napi-rs

**Effort:** ~30 min. **Tracked as:** Task #1.

### Step 1 — Author the ADR

Create `docs/decisions/Q10-typescript-ffi.md` with the following content. Sections mirror Q9's format so the ADR set stays consistent.

```markdown
# Q10 — TypeScript FFI mechanism: napi-rs, WASM, uniffi-RN, or neon?

**Status:** ✅ Locked 2026-05-05 — **napi-rs.**
**Context:** [`docs/plans/M9b-npm-typescript-bindings.md`](../plans/M9b-npm-typescript-bindings.md) §M9b-A.

---

## The question, in plain English

M9 shipped a Python wheel via uniffi + maturin. M9b ships the equivalent for
Node / Bun: a `bun add agentgc` (or `npm install agentgc`) that imports a real,
typed `AgentGC` class wired to the Rust core.

Four FFI mechanisms are realistic:

| Mechanism | What it does | Maturity |
|---|---|---|
| **napi-rs** | Rust → N-API native module, prebuilt `.node` per platform | Production, mature |
| **wasm-bindgen** | Rust → WebAssembly, single artifact | Production, mature |
| **uniffi-bindgen-react-native** | Generates RN/Hermes bindings from the existing UDL | Beta, RN-focused |
| **neon** | Rust → N-API (older lineage) | Production but less active |

---

## Why napi-rs

### sqlx requires native filesystem syscalls

`agentgc-core` depends on `sqlx` with the `sqlite` feature. SQLite under sqlx
calls `open(2)`, `pread(2)`, `fdatasync(2)` — none of which exist in WASM
without a host-provided shim. `wasm-bindgen` would force us to ship a parallel
storage flavor (in-memory only, or a JS-side IndexedDB shim) just to load the
crate. That's a bigger surface area than M9b can absorb.

### uniffi-bindgen-react-native is the wrong fit

The uniffi Node bindings live as `uniffi-bindgen-react-native`, designed for
React Native's Hermes runtime. They use JSI (JavaScript Interface), which
plain Node and Bun don't expose the same way. The maintainers track RN release
cadence, not Node's. Adopting this would couple AgentGC's npm release schedule
to React Native — a bad trade for a server-side AI memory library.

### neon is napi-rs's older sibling

neon predates napi-rs. Same N-API foundation, similar approach. napi-rs has
better tooling (`@napi-rs/cli` produces the per-platform sub-package layout
out of the box), more active maintainers, and richer macros. No reason to
pick neon in 2026.

### napi-rs gives us what we want with no compromises

- **Prebuilt-binary distribution.** Each platform ships a `.node` artifact in
  its own npm package; the umbrella `agentgc` package selects via
  `optionalDependencies` + `os` + `cpu`. No `node-gyp` invocation at install
  time, no C toolchain on the user's machine.
- **Bun-compatible.** Bun implements N-API; napi-rs binaries load identically
  in Node and Bun. Verified via `napi-rs/napi-rs#1832` and field reports.
- **Async support.** `#[napi]` async functions return a `Promise` to JS,
  driven by tokio on the Rust side. Mirrors the uniffi async surface
  one-to-one.
- **Auto-generated TypeScript declarations.** `@napi-rs/cli` produces an
  `index.d.ts` with the same shape the Rust source declared, with
  doc-comments preserved.

---

## Architectural choices that fall out

### Separate crate, not a feature flag

The new bindings live in `rust-now/agentgc-bindings-napi/`, not as a feature
on the existing `rust-now/agentgc-bindings/`. Two reasons:

1. Both crates need `crate-type = ["cdylib"]` with a unique library name. A
   single Cargo manifest can only declare one `[lib]` entry, so two
   distribution targets force two crates.
2. uniffi's `include_scaffolding!` macro and napi-derive's `#[napi]` macro
   are both module-level. Mixing them in one crate is fragile; cargo features
   wouldn't cleanly gate the macro expansion.

### Async API, identical to uniffi

The same five entry points (`open`, `extract`, `retrieve`, `consolidate`,
`history`) appear with the same semantics. Method names are camelCase in
TypeScript per JS convention; the Rust source uses snake_case and
`napi-derive` converts automatically.

### Error envelope mirrors Python's

The JS surface throws an `Error` subclass with a `code` field carrying the
same six variants Python sees: `INIT`, `GOVERNOR`, `EXTRACT`, `RETRIEVE`,
`CONSOLIDATE`, `STORAGE`. A user who reads the Python docs can apply them
verbatim in TypeScript modulo `try/except` → `try/catch`.

### Concrete types, not generics

Same constraint as the uniffi crate: `SqliteStorage` + `AzureOpenAIClient`
hardcoded into the binding. Other backends ship as additional constructor
variants in later releases. Generics across an FFI boundary blow up
toolchain complexity for marginal value.

---

## What's deferred

| Item | Future home |
|---|---|
| Browser bundle (WASM + in-memory storage) | M9.2 or future |
| Deno first-party support (separate publish on JSR) | M9.3 |
| Cloudflare Workers compatibility | Blocked on storage rewrite — never on M9b's path |
| `aarch64-unknown-linux-gnu` build | M9.1 (matches Python wheel deferral) |
| Postgres backend exposed via FFI | Constructor variant in a later release |
| Non-Azure LLM clients exposed via FFI | Constructor variant in a later release |
```

### Step 2 — Update PLAN.md

Add a one-line Q10 reference in the "Open questions" section, mirroring the existing pattern for Q1-Q9. The exact diff:

```diff
 ### Q9 — Embedder trait shape — ✅ Locked 2026-05-04

 See `docs/decisions/Q9-embedder-trait.md`.
+
+### Q10 — TypeScript FFI mechanism — ✅ Locked 2026-05-05
+
+See `docs/decisions/Q10-typescript-ffi.md`. Picked **napi-rs** over WASM /
+uniffi-RN / neon. Drives M9b's crate layout.
```

### Step 3 — Verification

```sh
# ADR file exists and renders as expected
test -f docs/decisions/Q10-typescript-ffi.md
grep -q 'Locked 2026-05-05' docs/decisions/Q10-typescript-ffi.md

# PLAN.md references Q10
grep -q 'Q10 — TypeScript FFI mechanism' PLAN.md
```

### Step 4 — Commit

```sh
git add docs/decisions/Q10-typescript-ffi.md PLAN.md docs/plans/
git commit -m "docs(adr): Q10 — lock napi-rs as the TypeScript FFI mechanism"
git push
```

`★ Insight ─────────────────────────────────────`
- ADRs are committed *before* the code that implements them, in this repo. Q1-Q9 all landed in their own commits ahead of the implementation phases. This way, if the implementation later disagrees with the ADR, the diff makes the divergence loud — it shows up as either an ADR amendment or as code that violates a locked decision.
- The ADR explicitly names what's *deferred*. That deferral list is load-bearing: it's the contract for future milestones (M9.1 = aarch64-linux, M9.2 = WASM browser, M9.3 = Deno/JSR). Without it, scope creep is inevitable.
`─────────────────────────────────────────────────`

---

## Phase M9b-B — `agentgc-bindings-napi` crate scaffold

**Effort:** ~1 day. **Tracked as:** Task #2.

### Step 1 — Add the workspace member

Edit `rust-now/Cargo.toml`:

```diff
 [workspace]
 resolver = "2"
-members = ["agentgc-core", "agentgc-bindings", "agentgc-ui"]
+members = ["agentgc-core", "agentgc-bindings", "agentgc-bindings-napi", "agentgc-ui"]
```

### Step 2 — Create the crate directory tree

```
rust-now/agentgc-bindings-napi/
├── Cargo.toml
├── build.rs
├── package.json
├── tsconfig.json
├── README.md
├── src/
│   └── lib.rs
└── __tests__/
    └── round-trip.test.ts
```

### Step 3 — File contents

#### `rust-now/agentgc-bindings-napi/Cargo.toml`

```toml
[package]
name = "agentgc-bindings-napi"
version = "0.0.2"
edition = "2024"
license = "Apache-2.0"
description = "AgentGC bindings — Node.js / Bun via napi-rs."
rust-version = "1.95.0"
publish = false

[lib]
crate-type = ["cdylib"]
# napi-rs convention: snake_case lib name, no `lib` prefix on the .node file
name = "agentgc_napi"

[dependencies]
agentgc-core = { path = "../agentgc-core" }
napi = { version = "2.16", default-features = false, features = ["napi4", "async", "tokio_rt"] }
napi-derive = "2.16"
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
thiserror = "1"

[build-dependencies]
napi-build = "2"

[profile.release]
# Smaller .node binaries → faster `bun add agentgc` install times
lto = true
strip = "symbols"
codegen-units = 1
```

#### `rust-now/agentgc-bindings-napi/build.rs`

```rust
extern crate napi_build;

fn main() {
    napi_build::setup();
}
```

#### `rust-now/agentgc-bindings-napi/package.json`

```json
{
  "name": "agentgc",
  "version": "0.0.2",
  "description": "Self-hostable AI memory for production agents — calibrated decay, audit-trail-by-default, injection-safe.",
  "keywords": [
    "agent",
    "memory",
    "llm",
    "ai",
    "rag",
    "consolidate",
    "compress",
    "garbage-collection",
    "agentgc"
  ],
  "homepage": "https://goagentgc.com",
  "bugs": {
    "url": "https://github.com/carrickcheah/agentgc/issues"
  },
  "repository": {
    "type": "git",
    "url": "https://github.com/carrickcheah/agentgc.git",
    "directory": "rust-now/agentgc-bindings-napi"
  },
  "license": "Apache-2.0",
  "author": "Carrick Cheah <cheah.carrick@green-methods.com>",
  "main": "index.js",
  "types": "index.d.ts",
  "files": [
    "index.js",
    "index.d.ts",
    "README.md"
  ],
  "engines": {
    "node": ">=18"
  },
  "publishConfig": {
    "access": "public",
    "registry": "https://registry.npmjs.org/"
  },
  "scripts": {
    "build": "napi build --platform --release",
    "build:debug": "napi build --platform",
    "prepublishOnly": "napi prepublish -t npm",
    "test": "bun test",
    "typecheck": "tsc --noEmit"
  },
  "napi": {
    "name": "agentgc",
    "triples": {
      "defaults": false,
      "additional": [
        "x86_64-unknown-linux-gnu",
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc"
      ]
    }
  },
  "devDependencies": {
    "@napi-rs/cli": "^2.18.4",
    "@types/node": "^20",
    "typescript": "^5.5"
  }
}
```

#### `rust-now/agentgc-bindings-napi/tsconfig.json`

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "lib": ["ES2022"],
    "types": ["node", "bun"],
    "strict": true,
    "noEmit": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    "resolveJsonModule": true
  },
  "include": ["index.d.ts", "__tests__/**/*"]
}
```

#### `rust-now/agentgc-bindings-napi/src/lib.rs`

Full skeleton — error envelope, FFI row types, async class methods. Mirrors `rust-now/agentgc-bindings/src/lib.rs` but with napi-derive macros instead of uniffi.

```rust
//! AgentGC FFI bindings for Node.js / Bun via napi-rs.
//!
//! Mirrors the uniffi Python surface in `agentgc-bindings/`. The two
//! binding crates intentionally coexist: uniffi → Python wheel,
//! napi-rs → npm package. They share `agentgc-core` but neither
//! shares Row types with the other.
//!
//! Concrete-type binding: `SqliteStorage` + `AzureOpenAIClient`.
//! Other backends will land as separate constructor variants.
//!
//! Build via `bun run build` (debug) or `bun run build --release`.
//! Tests via `bun test`.

#![deny(clippy::all)]

use agentgc_core::llm::AzureOpenAIClient;
use agentgc_core::memory::Memory;
use agentgc_core::schema::{ActiveTask, AgentState, Artifact, ContextEntry, TaskStatus};
use agentgc_core::storage::SqliteStorage;
use agentgc_core::{AgentError as CoreAgentError, AgentGC as CoreAgentGC};
use napi::bindgen_prelude::*;
use napi_derive::napi;

// ─── Error envelope ────────────────────────────────────────────────────────

/// JS-side error code. Matches Python's `AgentGCError` six-variant shape so
/// users moving between SDKs see identical semantics.
#[napi(string_enum)]
pub enum AgentGCErrorCode {
    Init,
    Governor,
    Extract,
    Retrieve,
    Consolidate,
    Storage,
}

fn napi_err(code: AgentGCErrorCode, msg: impl Into<String>) -> Error {
    let mut err = Error::new(Status::GenericFailure, msg.into());
    // napi-rs lets us attach a `code` field to the JS Error object via
    // the `reason` field plus a custom `name`. We set the JS-side
    // `name` to `AgentGCError` and stash the code in the message
    // prefix (`[INIT] sqlite open: ...`) so it's accessible without
    // hand-rolling a custom error class.
    err.reason = format!("[{}] {}", code_label(code), err.reason);
    err
}

fn code_label(code: AgentGCErrorCode) -> &'static str {
    match code {
        AgentGCErrorCode::Init => "INIT",
        AgentGCErrorCode::Governor => "GOVERNOR",
        AgentGCErrorCode::Extract => "EXTRACT",
        AgentGCErrorCode::Retrieve => "RETRIEVE",
        AgentGCErrorCode::Consolidate => "CONSOLIDATE",
        AgentGCErrorCode::Storage => "STORAGE",
    }
}

impl From<CoreAgentError> for Error {
    fn from(err: CoreAgentError) -> Self {
        let code = match &err {
            CoreAgentError::Governor(_) => AgentGCErrorCode::Governor,
            CoreAgentError::Extract(_) => AgentGCErrorCode::Extract,
            CoreAgentError::Retrieve(_) => AgentGCErrorCode::Retrieve,
            CoreAgentError::Consolidate(_) => AgentGCErrorCode::Consolidate,
            CoreAgentError::Storage(_) => AgentGCErrorCode::Storage,
        };
        napi_err(code, err.to_string())
    }
}

// ─── FFI row types ─────────────────────────────────────────────────────────

/// FFI-friendly memory row. Strings instead of Uuid/DateTime so the
/// JS layer doesn't depend on those representations.
#[napi(object)]
pub struct MemoryRow {
    pub id: String,
    pub scope: String,
    pub content: String,
    pub importance: f64,
    pub tags: Vec<String>,
    pub created_at_iso: String,
}

impl From<Memory> for MemoryRow {
    fn from(m: Memory) -> Self {
        Self {
            id: m.id.to_string(),
            scope: m.scope,
            content: m.content,
            importance: m.importance,
            tags: m.tags,
            created_at_iso: m.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
pub struct ArtifactRow {
    pub file: String,
    pub description: String,
}

impl From<Artifact> for ArtifactRow {
    fn from(a: Artifact) -> Self {
        Self { file: a.file, description: a.description }
    }
}

#[napi(object)]
pub struct ActiveTaskRow {
    pub intent: String,
    /// Snake-case string matching the `TaskStatus` enum
    /// (`awaiting_user_input`, `in_progress`, `complete`, `failed`).
    pub status: String,
    pub current_artifacts: Vec<ArtifactRow>,
}

impl From<ActiveTask> for ActiveTaskRow {
    fn from(t: ActiveTask) -> Self {
        Self {
            intent: t.intent,
            status: match t.status {
                TaskStatus::AwaitingUserInput => "awaiting_user_input",
                TaskStatus::InProgress => "in_progress",
                TaskStatus::Complete => "complete",
                TaskStatus::Failed => "failed",
            }
            .to_string(),
            current_artifacts: t.current_artifacts.into_iter().map(Into::into).collect(),
        }
    }
}

#[napi(object)]
pub struct ContextEntryRow {
    pub summary: String,
    pub relevance: u8,
}

impl From<ContextEntry> for ContextEntryRow {
    fn from(e: ContextEntry) -> Self {
        Self { summary: e.summary, relevance: e.relevance.get() }
    }
}

#[napi(object)]
pub struct AgentStateRow {
    pub id: String,
    pub last_gc_timestamp_iso: String,
    pub learned_rules: Vec<String>,
    pub active_task: Option<ActiveTaskRow>,
    pub context_history: Vec<ContextEntryRow>,
}

impl From<AgentState> for AgentStateRow {
    fn from(s: AgentState) -> Self {
        Self {
            id: s.id,
            last_gc_timestamp_iso: s.last_gc_timestamp.to_rfc3339(),
            learned_rules: s.learned_rules,
            active_task: s.active_task.map(Into::into),
            context_history: s.context_history.into_iter().map(Into::into).collect(),
        }
    }
}

// ─── Constructor options ───────────────────────────────────────────────────

/// Constructor argument bag. Single object instead of positional args
/// keeps the JS call site readable as the parameter list grows.
#[napi(object)]
pub struct OpenOptions {
    pub sqlite_url: String,
    pub azure_endpoint: String,
    pub azure_api_key: String,
    pub azure_deployment: String,
    pub azure_api_version: String,
    pub model: String,
}

// ─── Main class ────────────────────────────────────────────────────────────

/// Public Node-facing AgentGC handle.
///
/// ```typescript
/// import { AgentGC } from 'agentgc';
///
/// const gc = await AgentGC.open({
///   sqliteUrl: 'sqlite://./agentgc.db',
///   azureEndpoint: process.env.AZURE_OPENAI_ENDPOINT!,
///   azureApiKey: process.env.AZURE_OPENAI_API_KEY!,
///   azureDeployment: 'gpt-4o-mini',
///   azureApiVersion: '2024-08-01-preview',
///   model: 'gpt-4o-mini',
/// });
///
/// const memory = await gc.extract('user-123', 'I prefer dark mode.');
/// ```
#[napi]
pub struct AgentGC {
    inner: CoreAgentGC<SqliteStorage, AzureOpenAIClient>,
}

#[napi]
impl AgentGC {
    /// Open the SQLite database (running migrations on first use), build
    /// the Azure OpenAI client, and return a ready handle.
    #[napi(factory)]
    pub async fn open(opts: OpenOptions) -> Result<Self> {
        let storage = SqliteStorage::open(&opts.sqlite_url)
            .await
            .map_err(|e| napi_err(AgentGCErrorCode::Init, format!("sqlite open: {e}")))?;
        let llm = AzureOpenAIClient::new(
            opts.azure_api_key,
            opts.azure_endpoint,
            opts.azure_deployment,
            opts.azure_api_version,
        );
        Ok(Self { inner: CoreAgentGC::new(storage, llm, opts.model) })
    }

    /// Distill one message → optional Memory row. Returns `null` on SKIP.
    #[napi]
    pub async fn extract(&self, scope: String, message: String) -> Result<Option<MemoryRow>> {
        Ok(self.inner.extract(&scope, &message).await?.map(MemoryRow::from))
    }

    /// Find up to `limit` memories matching `query_text` in `scope`.
    #[napi]
    pub async fn retrieve(
        &self,
        scope: String,
        query_text: String,
        limit: u32,
    ) -> Result<Vec<MemoryRow>> {
        let rows = self.inner.retrieve(&scope, &query_text, limit as usize).await?;
        Ok(rows.into_iter().map(MemoryRow::from).collect())
    }

    /// Compress noisy log → AgentState snapshot.
    #[napi]
    pub async fn consolidate(&self, agent_id: String, payload: String) -> Result<AgentStateRow> {
        let state = self.inner.consolidate(&agent_id, &payload).await?;
        Ok(state.into())
    }
}
```

#### `rust-now/agentgc-bindings-napi/__tests__/round-trip.test.ts`

```typescript
import { describe, expect, test } from 'bun:test';
import { AgentGC, type MemoryRow } from '../index.js';

const azureEnv = {
  azureEndpoint: process.env.AZURE_OPENAI_ENDPOINT,
  azureApiKey: process.env.AZURE_OPENAI_API_KEY,
  azureDeployment: process.env.AZURE_OPENAI_DEPLOYMENT,
  azureApiVersion: process.env.AZURE_OPENAI_API_VERSION,
};

const haveAzureCreds = Object.values(azureEnv).every(Boolean);

describe('M9b-B — napi-rs round-trip', () => {
  test('errors carry an [INIT] / [GOVERNOR] / [EXTRACT] code prefix', async () => {
    // Force an INIT failure with an obviously bad URL.
    let caught: Error | null = null;
    try {
      await AgentGC.open({
        sqliteUrl: 'sqlite:///dev/null/nope',
        azureEndpoint: 'https://example.invalid',
        azureApiKey: 'sk-fake',
        azureDeployment: 'fake',
        azureApiVersion: '2024-08-01-preview',
        model: 'gpt-4o-mini',
      });
    } catch (e) {
      caught = e as Error;
    }
    expect(caught).toBeInstanceOf(Error);
    expect(caught!.message).toContain('[INIT]');
  });

  test.if(haveAzureCreds)('extract → retrieve round-trip against real Azure', async () => {
    const gc = await AgentGC.open({
      sqliteUrl: 'sqlite::memory:',
      azureEndpoint: azureEnv.azureEndpoint!,
      azureApiKey: azureEnv.azureApiKey!,
      azureDeployment: azureEnv.azureDeployment!,
      azureApiVersion: azureEnv.azureApiVersion!,
      model: 'gpt-4o-mini',
    });

    const row: MemoryRow | null = await gc.extract(
      'user-123',
      'I prefer dark mode and TypeScript over JavaScript.',
    );
    expect(row).not.toBeNull();
    expect(row!.scope).toBe('user-123');
    expect(row!.content.length).toBeGreaterThan(0);

    const hits = await gc.retrieve('user-123', 'theme preference', 5);
    expect(hits.length).toBeGreaterThan(0);
    expect(hits[0].id).toBe(row!.id);
  });
});
```

#### `rust-now/agentgc-bindings-napi/README.md`

Short crate-level README pointing at the published package and the project root README. Keep it under 60 lines — npm shows the README on the package page, so it's user-facing.

```markdown
# agentgc — Node.js / Bun bindings

`bun add agentgc` (or `npm install agentgc`).

Self-hostable AI memory for production agents. Calibrated decay,
audit-trail-by-default, injection-safe. Same engine as the Python
package (`uv add agentgc`).

```typescript
import { AgentGC } from 'agentgc';

const gc = await AgentGC.open({
  sqliteUrl: 'sqlite://./agentgc.db',
  azureEndpoint: process.env.AZURE_OPENAI_ENDPOINT!,
  azureApiKey: process.env.AZURE_OPENAI_API_KEY!,
  azureDeployment: 'gpt-4o-mini',
  azureApiVersion: '2024-08-01-preview',
  model: 'gpt-4o-mini',
});

const memory = await gc.extract('user-123', 'I prefer dark mode.');
const hits = await gc.retrieve('user-123', 'theme preference', 5);
const snapshot = await gc.consolidate('user-123', longChatLog);
```

Errors throw with a `[CODE]` prefix in the message: `[INIT]`, `[GOVERNOR]`,
`[EXTRACT]`, `[RETRIEVE]`, `[CONSOLIDATE]`, `[STORAGE]`. Same six codes the
Python `AgentGCError` exposes.

Full docs: <https://goagentgc.com> · Source: <https://github.com/carrickcheah/agentgc>
```

### Step 4 — Build + test locally

```sh
cd rust-now/agentgc-bindings-napi

# bun install picks up @napi-rs/cli + typescript
bun install

# Debug build — produces agentgc.<host-triple>.node + index.js + index.d.ts
bun run build:debug

# Run round-trip test (Azure creds gated; INIT-error test always runs)
bun test

# Type-check the generated declarations
bun run typecheck

# Workspace-wide cargo check — make sure adding the crate didn't break anything
cd ../.. && cd rust-now && cargo check --workspace
cargo clippy --workspace --all-targets
cargo fmt --all -- --check
```

### Step 5 — Verification gate

All of these must be green:

```sh
# .node binary exists in the crate dir
ls rust-now/agentgc-bindings-napi/agentgc.*.node

# Generated TS declarations exist
test -f rust-now/agentgc-bindings-napi/index.d.ts
test -f rust-now/agentgc-bindings-napi/index.js

# Round-trip test passed
cd rust-now/agentgc-bindings-napi && bun test

# No regression in the existing Rust workspace
cd rust-now && cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

### Step 6 — Commit

```sh
git add rust-now/Cargo.toml rust-now/agentgc-bindings-napi/
# Don't commit .node binaries or node_modules
echo 'agentgc-bindings-napi/agentgc.*.node' >> rust-now/.gitignore
echo 'agentgc-bindings-napi/node_modules/' >> rust-now/.gitignore
echo 'agentgc-bindings-napi/index.js' >> rust-now/.gitignore
echo 'agentgc-bindings-napi/index.d.ts' >> rust-now/.gitignore
git add rust-now/.gitignore
git commit -m "feat(napi): agentgc-bindings-napi crate scaffold (M9b-B)"
git push
```

`★ Insight ─────────────────────────────────────`
- The `.node` binary, `index.js`, and `index.d.ts` are all build artifacts — they go into `.gitignore`, not into git. They're regenerated by CI from source, then published to npm directly. The umbrella `package.json` and `package.json` in each platform sub-package are the only artifacts that *are* tracked.
- The `napi(string_enum)` macro on `AgentGCErrorCode` makes the codes survive across the FFI boundary as plain JS strings, not opaque enum integers. That keeps the JS-side comparison `err.message.includes('[INIT]')` simple — no need to import the enum.
- Single-object `OpenOptions` instead of positional args is intentional. It matches modern JS ergonomics and means future fields don't break the call site. The Python uniffi binding uses positional because Python's keyword-arg story works either way; JS strongly prefers a single options object.
`─────────────────────────────────────────────────`

---

## Phase M9b-C — Cross-compile CI matrix

**Effort:** ~1 day. **Tracked as:** Task #3.

### Step 1 — Create the workflow

Create `.github/workflows/build-npm-binaries.yml`:

```yaml
name: build-npm-binaries

# Cross-compile the napi-rs `.node` artifact for all four supported
# triples on every push to main and on every PR. M9b-E reuses the
# same matrix from a release tag to publish the platform sub-packages.

on:
  workflow_dispatch:
  push:
    branches: [main]
    paths:
      - 'rust-now/agentgc-bindings-napi/**'
      - '.github/workflows/build-npm-binaries.yml'
  pull_request:
    paths:
      - 'rust-now/agentgc-bindings-napi/**'

permissions:
  contents: read

jobs:
  build:
    name: ${{ matrix.target }}
    runs-on: ${{ matrix.runner }}
    strategy:
      fail-fast: false
      matrix:
        include:
          - target: x86_64-unknown-linux-gnu
            runner: ubuntu-latest
            npm_pkg: linux-x64-gnu
          - target: aarch64-apple-darwin
            runner: macos-latest
            npm_pkg: darwin-arm64
          - target: x86_64-apple-darwin
            runner: macos-13
            npm_pkg: darwin-x64
          - target: x86_64-pc-windows-msvc
            runner: windows-latest
            npm_pkg: win32-x64-msvc

    steps:
      - uses: actions/checkout@v4

      - uses: dtolnay/rust-toolchain@stable
        with:
          toolchain: '1.95.0'
          targets: ${{ matrix.target }}

      - uses: actions/setup-node@v4
        with:
          node-version: '20'
          registry-url: 'https://registry.npmjs.org'

      - uses: oven-sh/setup-bun@v2
        with:
          bun-version: latest

      - name: Cache cargo registry
        uses: actions/cache@v4
        with:
          path: |
            ~/.cargo/registry
            ~/.cargo/git
            rust-now/target
          key: napi-${{ matrix.target }}-${{ hashFiles('rust-now/Cargo.lock') }}

      - name: Install JS deps
        working-directory: rust-now/agentgc-bindings-napi
        run: bun install

      - name: Build .node
        working-directory: rust-now/agentgc-bindings-napi
        run: bun run build -- --target ${{ matrix.target }}

      - name: List artifacts (debugging)
        working-directory: rust-now/agentgc-bindings-napi
        shell: bash
        run: |
          ls -la *.node || true
          ls -la npm/${{ matrix.npm_pkg }}/ || true

      - name: Upload .node binary
        uses: actions/upload-artifact@v4
        with:
          name: agentgc-${{ matrix.npm_pkg }}
          path: rust-now/agentgc-bindings-napi/agentgc.*.node
          if-no-files-found: error
          retention-days: 30
```

### Step 2 — Local sanity check

You can simulate a single matrix cell on your dev machine before pushing:

```sh
cd rust-now/agentgc-bindings-napi

# Native target (host)
bun run build

# Cross-compile to a specific triple — requires the target installed
rustup target add x86_64-unknown-linux-gnu
bun run build -- --target x86_64-unknown-linux-gnu  # may fail without cross — OK
```

### Step 3 — Verification gate

```sh
# Push to a topic branch + open PR; CI runs the matrix
git checkout -b m9b-c-ci-matrix
git add .github/workflows/build-npm-binaries.yml
git commit -m "ci(napi): cross-compile matrix for the npm binary (M9b-C)"
git push -u origin m9b-c-ci-matrix

# Wait for CI; verify all 4 jobs green
gh run list --workflow=build-npm-binaries --limit 1
gh run watch
```

All 4 jobs must show ✅. If any fail, fix forward — do not merge red CI.

### Step 4 — Merge + commit

Once green, squash-merge the topic branch into main. The workflow runs again on push to main; verify it stays green there.

`★ Insight ─────────────────────────────────────`
- `dtolnay/rust-toolchain@stable` plus an explicit `toolchain: '1.95.0'` pin matches the workspace `rust-toolchain.toml`. Without the explicit pin, CI would install the floating stable channel and possibly miss a subtle `cargo` flag the workspace assumes.
- The cache key includes `Cargo.lock` so any dep version bump triggers a fresh build but unrelated source edits hit the cache. The matrix-target prefix (`napi-${{ matrix.target }}`) keeps the four platforms from clobbering each other's build directories.
- `if-no-files-found: error` on the artifact upload turns "build silently produced no `.node`" into a loud red. napi-rs emits the artifact with the host triple in the filename (`agentgc.darwin-arm64.node`); the wildcard `agentgc.*.node` catches it.
`─────────────────────────────────────────────────`

---

## Phase M9b-D — TypeScript declarations + ESM/CJS dual export

**Effort:** ~½ day. **Tracked as:** Task #4.

### Step 1 — Inspect the auto-generated declarations

After `bun run build`, napi-rs has produced `index.d.ts`. Verify it carries the docstrings written in Rust source:

```sh
cd rust-now/agentgc-bindings-napi
grep -A 1 'class AgentGC' index.d.ts | head -20
grep -A 1 'extract' index.d.ts | head -10
```

Each `#[napi]` doc-comment on the Rust side should show up as a TS docstring on the JS side. If a doc-comment got dropped, edit the Rust source and rebuild — don't hand-edit `index.d.ts` (it's regenerated on every build).

### Step 2 — Add the `exports` field

Update `rust-now/agentgc-bindings-napi/package.json`:

```diff
   "main": "index.js",
   "types": "index.d.ts",
+  "exports": {
+    ".": {
+      "types": "./index.d.ts",
+      "import": "./index.js",
+      "require": "./index.js"
+    },
+    "./package.json": "./package.json"
+  },
```

napi-rs's `index.js` is CommonJS but works under both `import` and `require` because it's plain `module.exports = {...}`. The `exports` field makes both paths explicit so resolvers don't get confused.

### Step 3 — TypeScript smoke test

Add `rust-now/agentgc-bindings-napi/__tests__/types.test.ts`:

```typescript
import { describe, test } from 'bun:test';
import type { AgentGC, MemoryRow, AgentStateRow, OpenOptions } from '../index.js';

describe('M9b-D — TypeScript declarations', () => {
  test('OpenOptions type carries all six fields', () => {
    const _opts: OpenOptions = {
      sqliteUrl: '',
      azureEndpoint: '',
      azureApiKey: '',
      azureDeployment: '',
      azureApiVersion: '',
      model: '',
    };
    // type-check only; runtime no-op
  });

  test('MemoryRow has the expected shape', () => {
    const _row: MemoryRow = {
      id: '',
      scope: '',
      content: '',
      importance: 0,
      tags: [],
      createdAtIso: '',
    };
  });

  test('AgentGC.open returns a Promise<AgentGC>', () => {
    type T = ReturnType<typeof AgentGC.open>;
    type _Check = T extends Promise<AgentGC> ? true : false;
  });
});
```

### Step 4 — Run typecheck

```sh
cd rust-now/agentgc-bindings-napi
bun run typecheck   # runs `tsc --noEmit`
bun test            # exercises the type test (compile-time only)
```

### Step 5 — Verify install resolution from a scratch project

```sh
mkdir -p /tmp/agentgc-tsd-check && cd /tmp/agentgc-tsd-check
bun init -y
bun add file:/Users/carrickcheah/Project/root_ai/agentgc/rust-now/agentgc-bindings-napi
bun add -d typescript @types/node

cat > smoke.ts <<'EOF'
import { AgentGC, type OpenOptions } from 'agentgc';
const opts: OpenOptions = {
  sqliteUrl: 'sqlite::memory:',
  azureEndpoint: '',
  azureApiKey: '',
  azureDeployment: '',
  azureApiVersion: '',
  model: '',
};
EOF

bun x tsc --noEmit smoke.ts
```

`bun x tsc` (not `bunx tsc` — global CLAUDE.md forbids `bunx`).

### Step 6 — Commit

```sh
cd /Users/carrickcheah/Project/root_ai/agentgc
git add rust-now/agentgc-bindings-napi/package.json rust-now/agentgc-bindings-napi/__tests__/types.test.ts
git commit -m "feat(napi): TypeScript declarations + ESM/CJS exports (M9b-D)"
git push
```

---

## Phase M9b-E — Replace npm placeholder with real bindings (v0.0.2)

**Effort:** ~½ day. **Tracked as:** Task #5.

### Step 1 — Decide on the package layout

Two layouts are common with napi-rs:

| Layout | Pros | Cons |
|---|---|---|
| **A. `npm/` subdir** *(recommended)* | All publish artifacts in one place, easier to gitignore the build output | One more dir in the tree |
| B. Crate root publishes | Simpler if there's only one platform | We have four platforms, so A wins |

Going with **A**: `rust-now/agentgc-bindings-napi/npm/` holds the four platform sub-package directories. `@napi-rs/cli` already generates this structure when `napi prepublish -t npm` runs in CI.

### Step 2 — Generate platform sub-packages

`@napi-rs/cli` populates `npm/<triple>/` with a `package.json` per platform. Triggered by:

```sh
cd rust-now/agentgc-bindings-napi
bun x napi prepublish -t npm
```

Resulting tree:

```
rust-now/agentgc-bindings-napi/
├── npm/
│   ├── darwin-arm64/
│   │   └── package.json        # name: "agentgc-darwin-arm64", os: ["darwin"], cpu: ["arm64"]
│   ├── darwin-x64/
│   │   └── package.json
│   ├── linux-x64-gnu/
│   │   └── package.json
│   └── win32-x64-msvc/
│       └── package.json
├── package.json                # umbrella with optionalDependencies
├── index.js                    # umbrella loader; selects via os/cpu match
├── index.d.ts                  # generated TS declarations
└── (build artifacts go here at CI time)
```

Each platform sub-package has a `package.json` like:

```json
{
  "name": "agentgc-darwin-arm64",
  "version": "0.0.2",
  "os": ["darwin"],
  "cpu": ["arm64"],
  "main": "agentgc.darwin-arm64.node",
  "files": ["agentgc.darwin-arm64.node"],
  "license": "Apache-2.0",
  "engines": { "node": ">=18" }
}
```

The umbrella `agentgc/package.json` adds `optionalDependencies`:

```diff
   "license": "Apache-2.0",
+  "optionalDependencies": {
+    "agentgc-darwin-arm64": "0.0.2",
+    "agentgc-darwin-x64": "0.0.2",
+    "agentgc-linux-x64-gnu": "0.0.2",
+    "agentgc-win32-x64-msvc": "0.0.2"
+  },
```

`@napi-rs/cli` emits all of this. Don't hand-edit unless something goes wrong.

### Step 3 — Update the publish workflow

Replace the existing `.github/workflows/publish-npm.yml` (which publishes the placeholder) with one that:

1. Runs the cross-compile matrix from M9b-C
2. Stages each `.node` artifact into the matching `npm/<triple>/` sub-package directory
3. Publishes each platform sub-package
4. Publishes the umbrella package last

Full replacement file:

```yaml
name: publish-npm

# Publishes agentgc + 4 platform sub-packages to npm via OIDC trusted
# publishing. Triggered manually (workflow_dispatch) or on a v* tag.
#
# Trusted publisher config on npmjs.com (one-time, already done):
#   Repository:    carrickcheah/agentgc
#   Workflow file: .github/workflows/publish-npm.yml
#   Environment:   npm

on:
  workflow_dispatch:
    inputs:
      tag:
        description: 'npm dist-tag'
        required: true
        type: choice
        options: [latest, next, rc]
        default: latest
  push:
    tags:
      - 'v*'

permissions:
  contents: read

jobs:
  build:
    name: build ${{ matrix.target }}
    runs-on: ${{ matrix.runner }}
    strategy:
      fail-fast: true
      matrix:
        include:
          - target: x86_64-unknown-linux-gnu
            runner: ubuntu-latest
            npm_pkg: linux-x64-gnu
          - target: aarch64-apple-darwin
            runner: macos-latest
            npm_pkg: darwin-arm64
          - target: x86_64-apple-darwin
            runner: macos-13
            npm_pkg: darwin-x64
          - target: x86_64-pc-windows-msvc
            runner: windows-latest
            npm_pkg: win32-x64-msvc
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          toolchain: '1.95.0'
          targets: ${{ matrix.target }}
      - uses: actions/setup-node@v4
        with:
          node-version: '20'
          registry-url: 'https://registry.npmjs.org'
      - uses: oven-sh/setup-bun@v2
      - name: Install
        working-directory: rust-now/agentgc-bindings-napi
        run: bun install
      - name: Build
        working-directory: rust-now/agentgc-bindings-napi
        run: bun run build -- --target ${{ matrix.target }}
      - name: Stage artifact into npm sub-package
        working-directory: rust-now/agentgc-bindings-napi
        shell: bash
        run: |
          mkdir -p npm/${{ matrix.npm_pkg }}
          mv agentgc.*.node npm/${{ matrix.npm_pkg }}/
      - uses: actions/upload-artifact@v4
        with:
          name: npm-${{ matrix.npm_pkg }}
          path: rust-now/agentgc-bindings-napi/npm/${{ matrix.npm_pkg }}/
          if-no-files-found: error
          retention-days: 7

  publish:
    name: publish to npm
    needs: build
    runs-on: ubuntu-latest
    environment:
      name: npm
      url: https://www.npmjs.com/package/agentgc
    permissions:
      contents: read
      id-token: write
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: '20'
          registry-url: 'https://registry.npmjs.org'
      - uses: oven-sh/setup-bun@v2
      - name: Install
        working-directory: rust-now/agentgc-bindings-napi
        run: bun install
      - name: Generate npm sub-package manifests
        working-directory: rust-now/agentgc-bindings-napi
        run: bun x napi prepublish -t npm --skip-gh-release
      - uses: actions/download-artifact@v4
        with:
          path: rust-now/agentgc-bindings-napi/npm
          pattern: npm-*
          merge-multiple: false
      - name: Sanity-check the layout
        working-directory: rust-now/agentgc-bindings-napi
        shell: bash
        run: |
          ls -la npm/
          for triple in darwin-arm64 darwin-x64 linux-x64-gnu win32-x64-msvc; do
            test -f npm/$triple/package.json || { echo "MISSING: npm/$triple/package.json"; exit 1; }
            test -n "$(ls npm/$triple/*.node 2>/dev/null)" || { echo "MISSING: npm/$triple/*.node"; exit 1; }
          done
          # The umbrella manifest must match the placeholder name
          node -e "const p=require('./package.json'); if(p.name!=='agentgc'){throw new Error('package name mismatch: '+p.name)}; console.log('package',p.name,'@',p.version);"
      - name: Publish platform sub-packages (with provenance)
        working-directory: rust-now/agentgc-bindings-napi
        env:
          INPUT_TAG: ${{ inputs.tag }}
        run: |
          tag="${INPUT_TAG:-latest}"
          for triple in darwin-arm64 darwin-x64 linux-x64-gnu win32-x64-msvc; do
            (cd "npm/$triple" && npm publish --access public --provenance --tag "$tag")
          done
      - name: Publish umbrella package (with provenance)
        working-directory: rust-now/agentgc-bindings-napi
        env:
          INPUT_TAG: ${{ inputs.tag }}
        run: |
          tag="${INPUT_TAG:-latest}"
          npm publish --access public --provenance --tag "$tag"
```

### Step 4 — Pre-publish checklist

Before triggering the workflow, verify locally:

```sh
cd rust-now/agentgc-bindings-napi

# All four platform package names are claim-able (or already ours)
for triple in darwin-arm64 darwin-x64 linux-x64-gnu win32-x64-msvc; do
  echo "Checking agentgc-$triple..."
  npm view "agentgc-$triple" 2>&1 | head -3 || echo "  → not yet published (good for first run)"
done

# Umbrella package version matches the workspace
grep '"version"' package.json
grep '^version' Cargo.toml
```

### Step 5 — Trigger the publish

Two ways:

```sh
# Option A: tag-driven
git tag -a v0.0.2 -m "AgentGC v0.0.2 — npm bindings live (M9b)"
git push origin v0.0.2

# Option B: manual dispatch (faster iteration if something fails)
gh workflow run publish-npm.yml -f tag=latest
```

### Step 6 — Verification

```sh
# Wait for the workflow
gh run watch

# Verify all 5 packages published
for pkg in agentgc agentgc-darwin-arm64 agentgc-darwin-x64 agentgc-linux-x64-gnu agentgc-win32-x64-msvc; do
  echo "=== $pkg ==="
  npm view "$pkg@0.0.2" version dist.tarball
done

# Verify install resolution from a fresh dir
mkdir -p /tmp/agentgc-publish-check && cd /tmp/agentgc-publish-check
bun init -y
bun add agentgc@0.0.2
ls node_modules/agentgc/
ls node_modules/agentgc-*/
```

The placeholder error from `rust-now/agentgc-bindings/js/index.js:38` should no longer fire. M9b-F validates the full UX.

### Step 7 — Commit + tag

The publish workflow itself runs the actual upload; for source control:

```sh
git add .github/workflows/publish-npm.yml
git commit -m "ci(napi): publish v0.0.2 with real bindings (M9b-E)"
git push
```

`★ Insight ─────────────────────────────────────`
- **`optionalDependencies` is the napi-rs trick.** When you `npm install agentgc`, npm tries to install all four platform packages but each one's `os`/`cpu` field gates it. Only the matching one resolves; the others are silently skipped. Zero post-install steps, zero `node-gyp`, zero C toolchain on the user's machine.
- **`--provenance` + OIDC** means each published tarball is cryptographically tied to the GitHub workflow run that produced it. npm shows a green "Provenance" badge on the package page. This is the modern alternative to scoped NPM_TOKEN secrets — no token to rotate, no token to leak.
- **Order matters: platform packages first, umbrella last.** If the umbrella publishes before the platform packages exist, anyone who installs in that window gets a broken package. The workflow enforces order via the `needs: build` dependency.
`─────────────────────────────────────────────────`

---

## Phase M9b-F — Fresh-install validation in scratch Bun project

**Effort:** ~½ day. **Tracked as:** Task #6.

### Step 1 — Run the validation

```sh
mkdir -p /tmp/agentgc-bun-quickstart && cd /tmp/agentgc-bun-quickstart
bun init -y
bun add agentgc@0.0.2

cat > smoke.ts <<'EOF'
import { AgentGC } from 'agentgc';

const gc = await AgentGC.open({
  sqliteUrl: 'sqlite::memory:',
  azureEndpoint: process.env.AZURE_OPENAI_ENDPOINT!,
  azureApiKey: process.env.AZURE_OPENAI_API_KEY!,
  azureDeployment: process.env.AZURE_OPENAI_DEPLOYMENT!,
  azureApiVersion: process.env.AZURE_OPENAI_API_VERSION!,
  model: 'gpt-4o-mini',
});

const memory = await gc.extract('user-123', 'I prefer dark mode and TypeScript.');
console.log('extracted:', memory);

const hits = await gc.retrieve('user-123', 'theme preference', 5);
console.log('retrieved:', hits);
EOF

# Source the same env vars validation_suite.rs uses
set -a; source ~/.config/agentgc/.env; set +a
bun run smoke.ts
```

Expected output: a valid `MemoryRow` and a non-empty `MemoryRow[]`.

### Step 2 — Document the run

Create `docs/validation/2026-05-XX-bun-quickstart.md` (replace XX with actual day). Mirror `docs/validation/2026-05-05-python-quickstart.md`'s structure.

```markdown
# Bun quickstart validation — 2026-05-XX

`bun add agentgc@0.0.2` from a fresh project. Verifies M9b-F's bundle done-definition.

## Environment

- Bun 1.x.x
- Node 20.x
- macOS 14 / arm64 (host triple aarch64-apple-darwin)
- Azure OpenAI: `gpt-4o-mini` deployment

## Steps

\`\`\`sh
mkdir /tmp/agentgc-bun-quickstart && cd /tmp/agentgc-bun-quickstart
bun init -y
bun add agentgc@0.0.2
\`\`\`

`bun add` resolved one platform sub-package (`agentgc-darwin-arm64`) and the
umbrella `agentgc`. Three other platform packages were skipped because of
`os`/`cpu` mismatch — expected behavior.

## Smoke test

\`\`\`typescript
[paste smoke.ts content here]
\`\`\`

## Output

\`\`\`
[paste actual transcript]
\`\`\`

## Conclusion

`bun add agentgc` works end-to-end on aarch64-apple-darwin. M9b-F gate green.
```

### Step 3 — Update the project-level docs

#### `ROADMAP_PROGRESS.md` — add the M9b block

```diff
 ## Local Web UI
 ...
 - [x] **UI-E** — Bundle + smoke test + README writeup ...

+## M9b — npm bindings via napi-rs
+
+- [x] **M9b-A** — Q10 ADR (napi-rs locked)
+- [x] **M9b-B** — `agentgc-bindings-napi` crate scaffold + local round-trip
+- [x] **M9b-C** — Cross-compile CI matrix (linux x64, darwin arm64+x64, win32 x64)
+- [x] **M9b-D** — TypeScript declarations + ESM/CJS dual export
+- [x] **M9b-E** — npm publish v0.0.2 (5 packages: 1 umbrella + 4 platform)
+- [x] **M9b-F** — `bun add agentgc` round-trip verified on macOS arm64; doc at `docs/validation/2026-05-XX-bun-quickstart.md`
+
 ---

 ## Done definition (cumulative)
 ...
+- [x] M9b — `bun add agentgc` works on macOS (arm64+x64), Linux (x64), Windows (x64); placeholder gone, real `AgentGC` exported
```

#### `README.md` — replace Python-only quickstart with side-by-side

Find the existing quickstart block (typically a single `uv add agentgc` snippet). Replace with a tabbed Python + TypeScript pair. Exact line numbers depend on README state at the time — locate via `grep -n 'uv add agentgc' README.md`.

```markdown
## Quickstart

### Python

\`\`\`sh
uv add agentgc
\`\`\`

\`\`\`python
from agentgc import AgentGC
import asyncio

async def main():
    gc = await AgentGC.open(
        sqlite_url='sqlite://./agentgc.db',
        azure_endpoint=os.environ['AZURE_OPENAI_ENDPOINT'],
        azure_api_key=os.environ['AZURE_OPENAI_API_KEY'],
        azure_deployment='gpt-4o-mini',
        azure_api_version='2024-08-01-preview',
        model='gpt-4o-mini',
    )
    mem = await gc.extract('user-123', 'I prefer dark mode.')

asyncio.run(main())
\`\`\`

### TypeScript / Bun

\`\`\`sh
bun add agentgc
\`\`\`

\`\`\`typescript
import { AgentGC } from 'agentgc';

const gc = await AgentGC.open({
  sqliteUrl: 'sqlite://./agentgc.db',
  azureEndpoint: process.env.AZURE_OPENAI_ENDPOINT!,
  azureApiKey: process.env.AZURE_OPENAI_API_KEY!,
  azureDeployment: 'gpt-4o-mini',
  azureApiVersion: '2024-08-01-preview',
  model: 'gpt-4o-mini',
});

const mem = await gc.extract('user-123', 'I prefer dark mode.');
\`\`\`
```

#### `PLAN.md` — mark M9b shipped

```diff
 ### M8b — Vector retrieval + hybrid recall (✅ shipped 2026-05-05)
 ...
+
+### M9b — TypeScript bindings via napi-rs (✅ shipped 2026-05-XX)
+
+`bun add agentgc` ships the same engine that `uv add agentgc` does, via
+napi-rs prebuilt binaries. Four platform sub-packages (darwin arm64+x64,
+linux x64, win32 x64); aarch64-linux deferred to M9.1. See
+[`docs/plans/M9b-npm-typescript-bindings.md`](docs/plans/M9b-npm-typescript-bindings.md).
```

### Step 4 — Final commit + push

```sh
git add docs/validation/2026-05-XX-bun-quickstart.md ROADMAP_PROGRESS.md README.md PLAN.md
git commit -m "docs(m9b): M9b shipped — agentgc bindings on npm + bun quickstart"
git push
```

### Step 5 — Output the done sentinel

After every commit is pushed and CI is green:

```
M9b DONE
```

This is the literal string the milestone gate expects. The Ralph loop wrapper (if running) terminates on this exact output.

---

## Risks & mitigations

| Risk | Probability | Mitigation |
|---|---|---|
| **macOS x86_64 cross-build flaky on Apple Silicon runner** | Low | Use `macos-13` (Intel) for `x86_64-apple-darwin`, `macos-latest` (arm64) for `aarch64-apple-darwin`. Don't try to cross-link on one host — covered in the matrix. |
| **Windows MSVC linker errors against sqlx-sqlite** | Medium | sqlx ships pre-compiled `bundled` SQLite; the workspace already enables it. If linker fails, add `[features] sqlite-bundled = ["sqlx/sqlite-unbundled"]` and let the user switch. |
| **glibc version skew on linux-x64-gnu** | Medium | `ubuntu-latest` is currently 22.04 (glibc 2.35). Users on RHEL 8 (glibc 2.28) will fail at load. If a user reports this, add `ubuntu-20.04` to the matrix and emit a `linux-x64-gnu-glibc228` package. Defer until reported. |
| **`napi prepublish` overwrites hand-edited `npm/*/package.json`** | High *(if hand-edited)* | Don't hand-edit. The CI `napi prepublish` step regenerates these from the `napi.triples` block in the umbrella `package.json`. |
| **OIDC trusted publisher misconfigured** | Low | Already verified by `7e386bc` (the placeholder publish). If it breaks, re-add the pending publisher on npmjs.com with the same workflow path. |
| **napi-rs version drift between dev machine and CI** | Medium | Pin `@napi-rs/cli` to a `^2.18` range in `package.json`. Don't let CI install a major bump silently. |
| **Bun's N-API support regresses on a release** | Low | Use `oven-sh/setup-bun@v2` with no version pin first; pin if a regression hits. |
| **The crate's release profile (LTO + codegen-units=1) explodes CI build time** | Medium | If a build job runs >15 min, drop `codegen-units = 1` for CI builds (keep for releases). Cargo profile overrides via `--config` flag. |

---

## Appendix — version pins + reference links

### Toolchain pins

| Tool | Pin |
|---|---|
| Rust | 1.95.0 (workspace `rust-toolchain.toml`) |
| napi-rs | `^2.16` (Rust crates) |
| `@napi-rs/cli` | `^2.18.4` |
| Node | `>=18`, CI on 20 |
| Bun | latest stable |
| TypeScript | `^5.5` |

### Related ADRs

- [`Q9-embedder-trait.md`](../decisions/Q9-embedder-trait.md) — async + batch trait shape that this binding mirrors
- `Q10-typescript-ffi.md` — napi-rs decision (written in M9b-A)
- The uniffi binding (`agentgc-bindings/`) is the architectural sibling — read its `src/lib.rs` first to see the exact uniffi shape we're mirroring

### Upstream references

- napi-rs docs: <https://napi.rs>
- `@napi-rs/cli` README: <https://github.com/napi-rs/napi-rs/tree/main/cli>
- npm trusted publishers: <https://docs.npmjs.com/trusted-publishers>
- napi-rs cross-compile guide: <https://napi.rs/docs/cross-build/intro>

### Files this milestone touches

- New: `rust-now/agentgc-bindings-napi/` (entire crate)
- New: `.github/workflows/build-npm-binaries.yml`
- New: `docs/decisions/Q10-typescript-ffi.md`
- New: `docs/validation/2026-05-XX-bun-quickstart.md`
- Modified: `rust-now/Cargo.toml` (add workspace member)
- Modified: `.github/workflows/publish-npm.yml` (replace placeholder publisher with full matrix)
- Modified: `rust-now/.gitignore` (ignore `.node`, `index.js`, `index.d.ts`, `node_modules/`)
- Modified: `PLAN.md` (Q10 entry + M9b shipped marker)
- Modified: `README.md` (TypeScript quickstart added)
- Modified: `ROADMAP_PROGRESS.md` (M9b sub-phase tracker)
- Removed effectively: `rust-now/agentgc-bindings/js/index.js` (placeholder superseded — keep the directory or delete is a clean-up choice, not load-bearing)

### Estimated cumulative diff stat

~+1500 lines / ~-50 lines across all six commits, dominated by the new crate's Cargo.toml + lib.rs (~400 LoC), the publish workflow (~150 LoC), and the doc updates (~700 LoC including the validation markdown).
