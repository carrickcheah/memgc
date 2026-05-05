# Ralph Task: Execute M9b — TypeScript bindings via napi-rs

Execute the M9b roadmap end-to-end. Six sub-phases, executed sequentially in this order: M9b-A, M9b-B, M9b-C, M9b-D, M9b-E, M9b-F.

**Authoritative plan documents (read-only inputs, do not modify):**
- Strategic plan: [`docs/plans/M9b-npm-typescript-bindings.md`](docs/plans/M9b-npm-typescript-bindings.md)
- Detailed runbook (concrete code, file paths, commands): [`docs/plans/M9b-execution-detail.md`](docs/plans/M9b-execution-detail.md)

The runbook contains the exact code skeletons, Cargo.toml content, package.json content, workflow YAML, test scaffolds, commit messages, and verification gates for every sub-phase. Follow it literally unless reality reveals a need to deviate.

User pre-authorization: **approve all** — proceed through every sub-phase without prompting for confirmation. The user has pre-approved the entire M9b plan including npm publishes (M9b-E) and the version bump (v0.0.2 → v0.0.3 if M9b-E reveals a need; otherwise stay at v0.0.2).

## Progress tracking

Maintain `ROADMAP_PROGRESS.md` at the repo root as the single source of truth for state across iterations. The existing file already tracks M8b/M9/UI as `[x]`; preserve that history and append a new `## M9b — npm bindings via napi-rs` block at the bottom (above the cumulative done-definition).

On the first iteration, append all six sub-phases as `[ ]`:

```
## M9b — npm bindings via napi-rs

- [ ] **M9b-A** — Q10 ADR (napi-rs locked)
- [ ] **M9b-B** — agentgc-bindings-napi crate scaffold + local round-trip
- [ ] **M9b-C** — Cross-compile CI matrix (linux x64, darwin arm64+x64, win32 x64)
- [ ] **M9b-D** — TypeScript declarations + ESM/CJS dual export
- [ ] **M9b-E** — npm publish v0.0.2 (5 packages: 1 umbrella + 4 platform)
- [ ] **M9b-F** — `bun add agentgc` round-trip verified; doc at `docs/validation/2026-05-XX-bun-quickstart.md`
```

Then update the cumulative done-definition section to add a new bullet:

```
- [ ] M9b — `bun add agentgc` works on macOS (arm64+x64), Linux (x64), Windows (x64); placeholder gone, real `AgentGC` exported
```

Markers:
- `[ ]` not started
- `[WIP]` in progress
- `[x]` complete and pushed
- `[BLOCKED]` with one-line reason
- `[INTENTIONAL-DEVIATION]` with one-line reason

Update `ROADMAP_PROGRESS.md` at the start (`[WIP]`) and end (`[x]`) of every sub-phase, and commit that update with the phase work.

## Per-phase workflow

Repeat for every sub-phase, in order:

1. Mark the sub-phase `[WIP]` in `ROADMAP_PROGRESS.md`.
2. Re-read the relevant section of [`docs/plans/M9b-execution-detail.md`](docs/plans/M9b-execution-detail.md) to refresh scope, files touched, code skeletons, and done-when criteria.
3. Implement only what this sub-phase specifies. Do not bleed into the next sub-phase. The runbook lists concrete files and code; copy them verbatim except where a real-world adjustment is required (record any adjustment in the commit message).
4. Code-simplify: remove dead code, collapse duplication, clarify naming, match surrounding idioms.
5. Code-review: read your own diff critically — edge cases, error handling, trait bounds, async correctness, test coverage, no leaked secrets, no `console.log` / `dbg!` / `println!` debugging left behind.
6. Run locally and ensure ALL pass (where applicable to this phase):
   - `cargo fmt --all -- --check` (run from `rust-now/`)
   - `cargo clippy --workspace --all-targets -- -D warnings` (run from `rust-now/`)
   - `cargo test --workspace` (run from `rust-now/`)
   - For M9b-B/D/F: `bun test` and `bun run typecheck` from `rust-now/agentgc-bindings-napi/`
   - For M9b-C/E: workflow files validated by `gh workflow view` or `actionlint` if available; the actual run-green check happens after push
7. If anything fails: fix, re-review, re-run from step 4. Do not advance until all gates are green.
8. Verify the sub-phase done-when criteria from the runbook are actually met. If not, fix before advancing.
9. Write a clear conventional commit message scoped to this single sub-phase. Examples (also listed in the runbook):
   - `docs(adr): Q10 — lock napi-rs as the TypeScript FFI mechanism`
   - `feat(napi): agentgc-bindings-napi crate scaffold (M9b-B)`
   - `ci(napi): cross-compile matrix for the npm binary (M9b-C)`
   - `feat(napi): TypeScript declarations + ESM/CJS exports (M9b-D)`
   - `ci(napi): publish v0.0.2 with real bindings (M9b-E)`
   - `docs(m9b): M9b shipped — agentgc bindings on npm + bun quickstart`
10. Commit and push. **No `Co-Authored-By` trailer** (per CLAUDE.md hard rule).
11. Mark the sub-phase `[x]` in `ROADMAP_PROGRESS.md` and commit that update.
12. Only then move to the next sub-phase.

## Milestone-level gates

- **After M9b-A:** ADR is committed before any code lands. Q10 is the source of truth — implementation phases must match its locked decisions.
- **After M9b-B:** workspace `cargo test --workspace` is green; `bun test` is green; clippy warning-clean. Crate adds no regression to the existing uniffi (Python) crate.
- **After M9b-C:** all four CI matrix jobs green on `workflow_dispatch` or PR run. Do not advance to M9b-D with red CI.
- **After M9b-D:** generated `index.d.ts` carries Rust doc-comments; `bun run typecheck` green; install resolution works from a scratch dir.
- **After M9b-E:** all five npm packages live (`agentgc@0.0.2` umbrella + 4 platform sub-packages). `npm view` confirms each. The placeholder error from `rust-now/agentgc-bindings/js/index.js:38` no longer fires when a user `bun add agentgc`s.
- **After M9b-F:** validation doc committed, ROADMAP_PROGRESS.md updated, README.md gains a TypeScript quickstart section, PLAN.md marks M9b shipped.

## Constraints

- Never combine sub-phases in one commit. One sub-phase = one commit (plus its `[x]` flip in `ROADMAP_PROGRESS.md` which can be the same commit).
- Never skip the test/lint/typecheck gate, even for trivial doc changes. At minimum run `cargo fmt --check` and `cargo clippy`.
- The ADR (`docs/decisions/Q10-typescript-ffi.md`) must be written as a real ADR file in M9b-A before any code phase starts. The runbook contains the full ADR text; copy it.
- If a sub-phase is genuinely blocked — upstream API down (e.g. npm registry), dependency unavailable, ambiguous requirement the runbook does not resolve — mark it `[BLOCKED]` with a one-line reason in `ROADMAP_PROGRESS.md` and STOP. Do not skip-ahead past M9b-E (publish) since later phases depend on it.
- Do not modify the plan documents (`docs/plans/M9b-*.md`). They are read-only input. If a discrepancy between plan and reality emerges, log it in `ROADMAP_PROGRESS.md` as `[INTENTIONAL-DEVIATION]` with reason.
- **Hard rules from CLAUDE.md still apply:** `uv` not `pip`, `bun` not `bunx`/`npm install`/`pnpm`, no `Co-Authored-By` trailer, no Docker, no framework integrations in README, image assets in `docs/images/`.
- The single exception to "no `npm`": `npm publish` itself in the publish workflow (M9b-E). npm is the registry — we have to call its CLI to upload. `npm view` for verification is also fine.

## Completion

When every sub-phase in the new `## M9b — npm bindings via napi-rs` block in `ROADMAP_PROGRESS.md` is `[x]` or `[INTENTIONAL-DEVIATION]`, the M9b done-definition is met, and every commit is pushed, output exactly:

```
<promise>M9b DONE</promise>
```

The stop hook detects the `<promise>` tag with the literal text `M9b DONE` and terminates the loop. Do not output the promise tag at any other point — the loop will halt prematurely.

The done-definition:
- M9b — `bun add agentgc` works on macOS (arm64+x64), Linux (x64), Windows (x64); placeholder gone, real `AgentGC` exported, validation transcript committed under `docs/validation/`.

## After M9b

Out of scope for this loop. The user has parked **M9c — crates.io publish** as a separate milestone. Do not start it from this loop. After outputting `M9b DONE`, terminate.
