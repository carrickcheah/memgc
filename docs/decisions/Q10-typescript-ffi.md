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
crate. That is a bigger surface area than M9b can absorb without slipping
schedule, and it forks the storage contract — every future `Storage` change
would need verification against both backends.

### uniffi-bindgen-react-native is the wrong fit

The uniffi Node bindings live as `uniffi-bindgen-react-native`, designed for
React Native's Hermes runtime. They use JSI (JavaScript Interface), which
plain Node and Bun don't expose the same way. The maintainers track RN
release cadence, not Node's. Adopting this would couple AgentGC's npm release
schedule to React Native — a bad trade for a server-side AI memory library
whose primary install target is a Node/Bun process running on a developer
laptop or container.

### neon is napi-rs's older sibling

neon predates napi-rs. Same N-API foundation, similar approach. napi-rs has
better tooling (`@napi-rs/cli` produces the per-platform sub-package layout
out of the box), more active maintainers, richer macros (`#[napi(object)]`
auto-derives the JS object shape; neon requires hand-written conversion),
and a healthier release cadence. There is no reason to pick neon in 2026
unless you're maintaining an existing neon codebase.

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
  doc-comments preserved. No hand-maintained `.d.ts` to drift from the
  implementation.
- **sqlx works as-is.** napi-rs binaries are loaded into the host Node
  process; they have full filesystem and syscall access. The same
  `SqliteStorage` that the Python wheel uses works unchanged.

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
   wouldn't cleanly gate the macro expansion across two distinct binding
   ABIs.

The `agentgc-core` crate is the shared substrate. Both binding crates are
thin wrappers — neither owns business logic.

### Async API, identical to uniffi

The same five entry points (`open`, `extract`, `retrieve`, `consolidate`,
`history`) appear with the same semantics. Method names are camelCase in
TypeScript per JS convention; the Rust source uses snake_case and
`napi-derive` converts automatically. No surprises moving between SDKs.

### Error envelope mirrors Python's

The JS surface throws an `Error` with a `[CODE]` prefix in the message
carrying the same six variants Python sees: `INIT`, `GOVERNOR`, `EXTRACT`,
`RETRIEVE`, `CONSOLIDATE`, `STORAGE`. A user reading the Python docs can
apply them verbatim in TypeScript modulo `try/except` → `try/catch`.

A future revision may upgrade this to a custom `AgentGCError` class with a
strongly-typed `code` field, once napi-rs gains better support for custom
error subclasses across the boundary. The `[CODE]` prefix is the
forwards-compatible interim shape — a regex against `err.message` works
today, and a `instanceof AgentGCError` check would work tomorrow without
changing the wire payload.

### Concrete types, not generics

Same constraint as the uniffi crate: `SqliteStorage` + `AzureOpenAIClient`
hardcoded into the binding. Other backends ship as additional constructor
variants in later releases. Generics across an FFI boundary blow up
toolchain complexity for marginal value — the generic is paid in build time
and binary size, not runtime flexibility, since the FFI consumer can't
override the type parameters anyway.

### Single-object constructor argument

`AgentGC.open()` takes an `OpenOptions` object, not positional arguments.
Modern JS ergonomics, future-proof against new fields (a positional
constructor breaks at the call site when you add a parameter; a named-field
options object doesn't).

The Python uniffi binding stays positional — Python's keyword-arg story
makes either equivalent at the call site, and the existing public API
shouldn't churn.

---

## What's deferred

| Item | Future home |
|---|---|
| Browser bundle (WASM + in-memory storage) | M9.2 or future |
| Deno first-party support (separate publish on JSR) | M9.3 |
| Cloudflare Workers compatibility | Blocked on storage rewrite — never on M9b's path |
| `aarch64-unknown-linux-gnu` build | M9.1 (matches Python wheel deferral) |
| `linux-x64-musl` (Alpine) build | M9.1 (paired with aarch64) |
| Postgres backend exposed via FFI | Constructor variant in a later release |
| Non-Azure LLM clients exposed via FFI | Constructor variant in a later release |
| Custom `AgentGCError` class with typed `code` field | Forwards-compatible upgrade once napi-rs error-class support stabilizes |

---

## References

- napi-rs project: <https://napi.rs>
- `@napi-rs/cli` docs: <https://github.com/napi-rs/napi-rs/tree/main/cli>
- N-API stability guarantees: <https://nodejs.org/api/n-api.html#node-api-version-matrix>
- Bun N-API support: <https://bun.com/docs/api/n-api>
- Q9 (sibling ADR — async + batch trait shape this binding mirrors): [`Q9-embedder-trait.md`](Q9-embedder-trait.md)
