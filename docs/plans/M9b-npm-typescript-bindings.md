# M9b — TypeScript bindings via napi-rs

A focused plan for the npm shipping milestone. Mirrors the M9 (Python wheel) structure — sub-phases A–F, each with a hard "done when" gate.

Status: **Planned, not started**
Authored: 2026-05-05
FFI mechanism: **napi-rs** (locked — see [`Q10-typescript-ffi.md`](../decisions/Q10-typescript-ffi.md))
Supersedes: the placeholder package shipped in `7e386bc` (`agentgc` v0.0.1 on npm — pure-JS module that throws on import to stake the name).

---

## TL;DR

```
M9b-A  ─── ADR for napi-rs (decision lock + design notes)
M9b-B  ─── new crate `agentgc-bindings-napi/` + local `.node` + bun smoke test
M9b-C  ─── cross-compile CI matrix (4 platforms, mirrors M9-B)
M9b-D  ─── TypeScript declarations + ESM/CJS dual export
M9b-E  ─── replace npm placeholder; v0.0.2 publish via OIDC
M9b-F  ─── fresh-install validation in a scratch Bun project
```

**Total estimated effort:** ~3-4 focused days end-to-end.

| Sub-phase | Effort | What it unlocks |
|---|---|---|
| M9b-A — napi-rs ADR | 30 min | Decision committed; M9b-B unblocked |
| M9b-B — Crate scaffold + local round-trip | ~1 day | `bun test` exercises Rust→JS round-trip on host |
| M9b-C — Cross-compile CI matrix | ~1 day | `.node` artifacts for darwin-arm64, darwin-x64, linux-x64, win32-x64 |
| M9b-D — TS declarations + ESM/CJS | ~half day | `bun add agentgc` resolves to typed surface |
| M9b-E — Real npm publish | ~half day | placeholder gone; `bun add agentgc` does something |
| M9b-F — Fresh-install validation | ~half day | doc + transcript in `docs/validation/` |

**Per-phase workflow** (every phase): implement → simplify → review → fmt + clippy + test → fix on red → commit → push.

---

## Why napi-rs (and not the alternatives)

Detailed in [`Q10-typescript-ffi.md`](../decisions/Q10-typescript-ffi.md). One-line summary: napi-rs is the only mechanism that gives us prebuilt-binary distribution, sqlx compatibility (filesystem syscalls work), and Bun support without a parallel storage flavor.

Rejected alternatives:
- **WASM via wasm-bindgen** — would require an in-memory-only flavor of `Storage`; `sqlx-sqlite` does not work in WASM. Could ship later as a separate package for browser use.
- **uniffi-bindgen-react-native** — Hermes/JSI focused, immature for plain Node/Bun, would couple us to RN release cadence.
- **neon** — older, less active, weaker tooling than napi-rs.

---

## Phases

### M9b-A — napi-rs ADR (~30 min)

Write [`docs/decisions/Q10-typescript-ffi.md`](../decisions/Q10-typescript-ffi.md). Captures:
- The four-way decision (napi-rs / wasm / uniffi-RN / neon) and the trade-offs.
- The architectural choices that fall out: separate workspace member (`agentgc-bindings-napi/`) rather than feature-flagged into the existing uniffi crate, async API mirroring uniffi's, error envelope identical to Python's `AgentGCError.{INIT,GOVERNOR,EXTRACT,RETRIEVE,CONSOLIDATE,STORAGE}`.
- What we're explicitly *not* doing in M9b: WASM browser bundle, Deno first-party support, Cloudflare Workers (uses sqlx → Node-only).

Files touched:
- `docs/decisions/Q10-typescript-ffi.md` (new)
- `PLAN.md` (add an "## Q10" reference under "Open questions")

**Done when:** ADR committed; the napi-rs decision is the source of truth.

### M9b-B — `agentgc-bindings-napi` crate + local round-trip (~1 day)

Add a fourth workspace member that wraps the same surface uniffi exposes, but for Node/Bun via `#[napi]` annotations.

Crate layout:
```
rust-now/agentgc-bindings-napi/
├── Cargo.toml                 # cdylib, depends on agentgc-core + napi + napi-derive
├── build.rs                   # napi-build for bindgen
├── package.json               # @napi-rs/cli wired to `napi build`
├── src/
│   └── lib.rs                 # #[napi] wrappers around AgentGC
└── __tests__/
    └── round-trip.test.ts     # bun:test exercising open/extract/retrieve/consolidate
```

Surface (mirrors `agentgc.udl`):

```typescript
export class AgentGC {
  static open(opts: {
    sqliteUrl: string;
    azureEndpoint: string;
    azureApiKey: string;
    azureDeployment: string;
    azureApiVersion: string;
    model: string;
  }): Promise<AgentGC>;

  extract(scope: string, message: string): Promise<MemoryRow | null>;
  retrieve(scope: string, queryText: string, limit: number): Promise<MemoryRow[]>;
  consolidate(agentId: string, payload: string): Promise<AgentStateRow>;
}
```

Error envelope:
```typescript
export class AgentGCError extends Error {
  code: 'INIT' | 'GOVERNOR' | 'EXTRACT' | 'RETRIEVE' | 'CONSOLIDATE' | 'STORAGE';
}
```

**Done when:**
- `cd rust-now/agentgc-bindings-napi && bun run build` produces `agentgc.<host-triple>.node`
- `bun test` round-trips through the YAML schema (mirroring the Rust integration test in `agentgc-core/tests/`)
- The error envelope matches Python's six-variant shape (verified by a unit test that asserts `err.code === 'GOVERNOR'` on an oversized payload)
- `cargo clippy --all-targets -p agentgc-bindings-napi` clean
- The Rust workspace still builds — no regression to the uniffi crate

### M9b-C — Cross-compile CI matrix (~1 day)

Add `.github/workflows/build-npm-binaries.yml` mirroring the Python wheel matrix:

| Triple | Runner | npm sub-package |
|---|---|---|
| `x86_64-unknown-linux-gnu` | `ubuntu-latest` | `agentgc-linux-x64-gnu` |
| `aarch64-apple-darwin` | `macos-latest` | `agentgc-darwin-arm64` |
| `x86_64-apple-darwin` | `macos-13` | `agentgc-darwin-x64` |
| `x86_64-pc-windows-msvc` | `windows-latest` | `agentgc-win32-x64-msvc` |

`aarch64-linux-gnu` is **deferred to M9.1**, matching the Python wheel deferral pattern documented in `ROADMAP_PROGRESS.md`.

Each job:
1. `actions/checkout@v4`
2. `actions/setup-node@v4` with Node 20
3. Rust toolchain + target triple via `dtolnay/rust-toolchain`
4. `bun install` + `bun run build --target <triple> --release`
5. Upload `*.node` as artifact

**Done when:** All four jobs green on a workflow_dispatch run; artifacts attached.

### M9b-D — TypeScript declarations + ESM/CJS (~half day)

napi-rs auto-generates `index.d.ts` from `#[napi]` annotations. This phase polishes that output and wires up dual ESM/CJS exports.

Tasks:
- Verify generated `.d.ts` has docstrings (napi-rs reads doc-comments from Rust source)
- Add `package.json` `exports` field with `import` (ESM) + `require` (CJS) entries
- Add a TypeScript smoke test that imports the type and verifies it compiles under `tsc --noEmit`

**Done when:**
- Fresh `bun init -y && bun add file:../agentgc/rust-now/agentgc-bindings-napi` resolves to a fully-typed surface
- VSCode IntelliSense shows the docstrings written in Rust
- `tsc --noEmit` passes against the smoke test

### M9b-E — Replace the npm placeholder (~half day)

The placeholder lives at `rust-now/agentgc-bindings/js/`. Replace it with the napi-rs build output, or move the publishable package to `rust-now/agentgc-bindings-napi/npm/`.

The standard napi-rs publishing layout:

```
rust-now/agentgc-bindings-napi/
├── npm/
│   ├── darwin-arm64/package.json    # platform sub-package
│   ├── darwin-x64/package.json
│   ├── linux-x64-gnu/package.json
│   └── win32-x64-msvc/package.json
└── package.json                      # umbrella with optionalDependencies
```

The umbrella `agentgc` package:
- Uses `optionalDependencies` to declare each platform sub-package
- npm picks the right one at install time based on `os` + `cpu` fields in the sub-package's `package.json`
- Falls back to a clear error if no platform matches

Workflow updates:
- `.github/workflows/publish-npm.yml` extended to publish all 4 platform packages first, then the umbrella
- `working-directory` updates to point at the new layout
- `package.json` validation extended to cover the platform sub-packages

**Done when:**
- `npm view agentgc@0.0.2` shows the new version live
- `npm view agentgc-darwin-arm64@0.0.2` (and the other 3 platforms) live
- The OIDC workflow ran successfully (no manual NPM_TOKEN)
- The placeholder error from `rust-now/agentgc-bindings/js/index.js:38` is gone

### M9b-F — Fresh-install validation (~half day)

Mirror `docs/validation/2026-05-05-python-quickstart.md`.

Steps:
1. `mkdir /tmp/agentgc-bun-quickstart && cd $_`
2. `bun init -y`
3. `bun add agentgc`
4. Write a 5-line script that opens a SQLite DB, calls `extract` on a fixed message, prints the resulting row
5. `bun run script.ts`
6. Capture transcript + screenshot
7. Document at `docs/validation/2026-05-XX-bun-quickstart.md`

Then update:
- `ROADMAP_PROGRESS.md` — add a `## M9b — npm bindings` block with all sub-phases marked `[x]`
- `README.md` — replace the Python-only quickstart with a tabbed Python + TypeScript snippet
- `PLAN.md` — add M9b under the milestone list as `(✅ shipped 2026-05-XX)`

**Done when:** Validation doc committed; ROADMAP_PROGRESS / README / PLAN updated; bundle done-definition met.

---

## Done definition (cumulative)

- [ ] M9b — `bun add agentgc` works on macOS (arm64+x64), Linux (x64), Windows (x64); verified via fresh-project install in `docs/validation/2026-05-XX-bun-quickstart.md`
- [ ] All four cross-compile jobs green in CI
- [ ] Placeholder is gone — real `AgentGC` class exported
- [ ] OIDC publish flow works end-to-end (no manual tokens)

When all sub-phases above are `[x]` AND the bundle done-definition is met AND every commit is pushed, output exactly: `M9b DONE`.

---

## Out of scope (for M9b — see future milestones)

| Item | Future home |
|---|---|
| Browser bundle (WASM, in-memory storage only) | M9.2 or future |
| Deno first-party support (separate publish on JSR) | M9.3 |
| Cloudflare Workers compatibility | Blocked on storage rewrite — never on M9b's path |
| Bindings for Postgres backend | Constructor variant in a later release; M9b ships with SQLite only (mirrors uniffi) |
| Bindings for non-Azure LLM clients | Constructor variant in a later release; M9b ships with `AzureOpenAIClient` only |
| `aarch64-unknown-linux-gnu` build | Deferred to M9.1 (matches Python wheel deferral) |

## After M9b: M9c (parked)

Per user direction (2026-05-05): once M9b ships, the next milestone is **M9c — crates.io publish**. Sub-phases TBD; will be planned at M9c-A time. Goal: stake the `agentgc` and/or `agentgc-core` name on crates.io and publish v0.0.2 of the Rust core as a real consumable crate.
