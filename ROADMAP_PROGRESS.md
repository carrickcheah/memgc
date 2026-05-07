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
- [INTENTIONAL-DEVIATION] **M9-C** — TestPyPI staging skipped per maintainer choice; wheel pre-validated locally + in CI matrix
- [x] **M9-D** — Production PyPI publish (run 25358409793) — `agentgc` v0.0.1 live on https://pypi.org/project/agentgc/
- [x] **M9-E** — `uv add agentgc` + `import agentgc` round-trip verified in fresh venv; doc at `docs/validation/2026-05-05-python-quickstart.md`

## Local Web UI

- [x] **UI-A** — `Storage::dry_sweep` + `score_breakdown` + audit ring buffer (in agentgc)
- [x] **UI-B** — `agentgc-ui` crate scaffold (axum + Bun + React + Vite + Tailwind)
- [x] **UI-C** — 5 read-only handlers (scopes, memory, lineage, sweep preview, audit) — committed in same commit as UI-B
- [x] **UI-D** — 5 React views (scope explorer, row inspector, lineage timeline, sweep preview, recent activity) — committed in same commit as UI-B
- [x] **UI-E** — Bundle + smoke test + README writeup (screenshot embed deferred — chrome-in-claude couldn't surface on-disk path; manual save is a 30s follow-up)

## M9b — npm bindings via napi-rs

Plan: [`docs/plans/M9b-npm-typescript-bindings.md`](docs/plans/M9b-npm-typescript-bindings.md) + [`docs/plans/M9b-execution-detail.md`](docs/plans/M9b-execution-detail.md) (read-only).

- [x] **M9b-A** — Q10 ADR (napi-rs locked)
- [x] **M9b-B** — `agentgc-bindings-napi` crate scaffold + local round-trip
- [x] **M9b-C** — Cross-compile CI matrix (linux x64, darwin arm64+x64, win32 x64)
- [x] **M9b-D** — TypeScript declarations + ESM/CJS dual export
- [x] **M9b-E** — Linux-x64-gnu shipped via Azure VM self-hosted runner — `agentgc@0.0.2` live at <https://www.npmjs.com/package/agentgc> (run 25378642626; 9.6 MB unpacked, .node bundled into umbrella).
- [INTENTIONAL-DEVIATION] **M9b-E details** — single all-in-one umbrella package (not the conventional optionalDependencies + sub-packages model) macOS arm64+x64 and Windows x64 deferred to M9.1 — full deviation rationale in the M9.1 deferral block below. The original 4-platform matrix hit GitHub Actions billing on run 25373268364 (cross-platform GitHub-hosted runners blocked); pivoted to mirror the carrickcheah/ai-contact-bun pattern of `runs-on: self-hosted` on an Azure VM, paid via Azure subscription instead of GitHub Actions minutes. Single platform ships in v0.0.2; production users on Linux x64 (the dominant npm-install target — containers, cloud workers) covered. macOS / Windows users use the Python wheel (`uv add agentgc`) until M9.1.

### M9.1 (deferred from M9b-E)

- [ ] **M9.1-A** — macOS arm64 (`aarch64-apple-darwin`) — needs self-hosted Mac runner OR restored GitHub Actions billing
- [ ] **M9.1-B** — macOS x64 (`x86_64-apple-darwin`) — same as above; may cross-compile from M9.1-A's runner
- [WIP-as-M9.1-W] **M9.1-C** — Windows x64 (`x86_64-pc-windows-msvc`) — moving forward as M9.1-Windows below
- [ ] **M9.1-D** — Linux aarch64 (`aarch64-unknown-linux-gnu`) — original M9.1 deferral; cross-compile from x64 self-hosted runner via QEMU or cross-rs
- [ ] **M9.1-E** — Linux x64 musl (`x86_64-unknown-linux-musl`) — for Alpine compatibility

When v0.0.2 is live, evaluate which platform to add first based on user demand.

## M9c — crates.io publish

Adds `cargo add agentgc` to the install matrix, alongside the existing `uv add agentgc` (PyPI) and `bun add agentgc` (npm). Names verified available on crates.io as of 2026-05-05.

- [x] **M9c-A** — Cargo.toml publishability audit + `cargo publish --dry-run` — agentgc packaged 40 files / 137KB compressed; verifies cleanly with no warnings
- [x] **M9c-B** — `agentgc@0.0.2` LIVE on crates.io (2026-05-05T17:57:05Z). 40 files / 137 KB compressed. Token issued via chrome-now agent at <https://crates.io/settings/tokens>; user verified email `cheah.carrick@gmail.com` to satisfy crates.io's first-publish gate. Reachable via `cargo add agentgc` and `cargo search agentgc`.
- [x] **M9c-C** — Trusted publisher configured at <https://crates.io/crates/agentgc/settings> (publisher: GitHub, repo: carrickcheah/agentgc, workflow: `publish-cargo.yml`, env: `cargo`). publish-cargo.yml uses `rust-lang/crates-io-auth-action@v1` to exchange the GitHub OIDC token for a short-lived crates.io token at publish time. Future tag pushes trigger token-less publishes.
- [x] **M9c-D** — README quickstart now lists `cargo add agentgc` alongside `uv add agentgc` and `bun add agentgc` (commit 5707a50).

## M9.1 — Windows VM + extended platform binaries

Provisions a dedicated Windows VM via the Microsoft Azure Sponsorship subscription and ships Windows binaries on npm + PyPI alongside the Linux x64 ones. macOS stays deferred (see M9.2 below).

- [x] **M9.1-W-A** — Provisioned `agentgc-win-vm` via `az` CLI: Standard_B2ms (2 vCPU, 8GB RAM, burstable), Windows Server 2022 Datacenter, 128GB OS disk, southeast-asia, RG-AI-CONTACT-VM (same as ai-contact-vm). Public IP 4.193.225.143; NSG locked down (no inbound — management via `az vm run-command invoke`). Auto-shutdown configured for 23:00 SGT (15:00 UTC). Admin password stored locally outside repo.
- [x] **M9.1-W-B** — Toolchain installed via `az vm run-command` (no RDP/WinRM): Visual Studio 2022 Build Tools (VCTools workload), Rust 1.95.0 with x86_64-pc-windows-msvc, Node 24.0.0, Python 3.12.10, Bun 1.3.13. Runner `agentgc-windows-runner` registered with labels {self-hosted, Windows, X64, azure}, running as Windows service (StartType=Automatic).
- [x] **M9.1-W-C** — `agentgc@0.1.0` LIVE on npm with Linux x64 + Windows x64 binaries bundled into a single umbrella (run 25387632604). Drops `os: ["linux"]` lock; new `os: ["linux","win32"], cpu: ["x64"]`. Auto-generated `index.js` loader picks the right `.node` at import time. Tarball ~10MB unpacked.
- [x] **M9.1-W-D** — `agentgc 0.0.2` LIVE on PyPI with Windows x64 wheel (`agentgc-0.0.2-py3-none-win_amd64.whl`, 4.8 MB). Shipped 2026-05-05T07:13 via run 25362924535 — the *previous* GitHub-hosted CI path, which was the last green 4-platform build before GHA billing was exhausted. The new self-hosted Windows runner job in `build-python-wheels.yml` is wired and validated (run 25391077804 green on linux + windows + collect, 2026-05-05T17:13), so v0.0.3+ rebuilds from the self-hosted matrix.
- [x] **M9.1-W-E** — Fresh-install validation green on `agentgc-win-vm` (Windows Server 2022, AMD64). `uv add agentgc` resolves `agentgc-0.0.2-py3-none-win_amd64.whl` and `import agentgc` exposes `AgentGC`; `bun add agentgc` installs the umbrella package and `agentgc.win32-x64-msvc.node` (9.9 MB) loads in both bun 1.3.13 and node v24.0.0 with the full surface (`AgentGC.open`, `consolidate`, `extract`, `retrieve`) intact. Transcript: [`docs/validation/2026-05-06-windows-quickstart.md`](docs/validation/2026-05-06-windows-quickstart.md). VM access via `az vm run-command invoke` (no inbound).

### M9.2 (in progress)

- [ ] macOS arm64 + x64 — needs self-hosted Mac (Azure Mac Pro is expensive; cross-compile from Linux is fragile)
- [x] **Linux aarch64 (PyPI)** — `agentgc==0.0.4` LIVE on PyPI with `agentgc-0.0.4-py3-none-manylinux_2_17_aarch64.manylinux2014_aarch64.whl` (4.3 MB, run [25422933033](https://github.com/carrickcheah/agentgc/actions/runs/25422933033), 2026-05-06T07:31Z). Cross-compiled from the existing x64 self-hosted Linux runner via `maturin-action` with `target: aarch64` + `manylinux: '2014'`. The cross GCC didn't define `__ARM_ARCH` automatically when assembling ring's ARM .S files (run [25420647174](https://github.com/carrickcheah/agentgc/actions/runs/25420647174)) — fix landed via `CFLAGS_aarch64_unknown_linux_gnu="-march=armv8-a -D__ARM_ARCH=8"` in `before-script-linux`. End-to-end validated: `pip install agentgc==0.0.4` in arm64 `python:3.12-slim` container under QEMU resolves the manylinux_aarch64 wheel and imports cleanly with `__version__ == "0.0.4"`. Transcript: [`docs/validation/2026-05-06-pypi-aarch64-quickstart.md`](docs/validation/2026-05-06-pypi-aarch64-quickstart.md).
- [x] **Linux aarch64 (npm)** — `agentgc@0.1.2` LIVE on npm with `agentgc.linux-arm64-gnu.node` (8.8 MB) bundled into the umbrella (run [25424300826](https://github.com/carrickcheah/agentgc/actions/runs/25424300826), 2026-05-06T08:43Z). Cross-compiled via apt's `gcc-aarch64-linux-gnu` + `libc6-dev-arm64-cross` + per-target cc-rs env vars (`CFLAGS_aarch64_unknown_linux_gnu="-march=armv8-a -D__ARM_ARCH=8 --sysroot=/usr/aarch64-linux-gnu"`). Three iterations on the build pipeline (commits `76d28ea` → `36907a2` → `abeea3f`) — each cited the specific failed run. End-to-end validated: `npm install agentgc@0.1.2` in arm64 `node:24-slim` container under QEMU unpacks all four `.node` files; the umbrella loader picks the arm64 binary correctly; full surface intact. Transcript: [`docs/validation/2026-05-06-npm-aarch64-quickstart.md`](docs/validation/2026-05-06-npm-aarch64-quickstart.md).
- [x] Linux x64 musl (npm) — `agentgc@0.1.1` LIVE on npm with `agentgc.linux-x64-musl.node` bundled (run [25408987541](https://github.com/carrickcheah/agentgc/actions/runs/25408987541), 2026-05-06T00:14Z). Built via `messense/rust-musl-cross:x86_64-musl` Docker image (bare apt `musl-tools` failed on `libgcc_s.so.1` — see run [25407698585](https://github.com/carrickcheah/agentgc/actions/runs/25407698585)). End-to-end validated: `npm install agentgc@0.1.1` on Alpine 3.19 unpacks all 3 `.node` files; the umbrella loader's `isMusl()` correctly picks the musl binary; full surface (`AgentGC.open`, `consolidate`, `extract`, `retrieve`) intact. Transcript: [`docs/validation/2026-05-06-alpine-musl-quickstart.md`](docs/validation/2026-05-06-alpine-musl-quickstart.md).
- [x] Linux x64 musl (PyPI) — `agentgc==0.0.3` LIVE on PyPI with `agentgc-0.0.3-py3-none-musllinux_1_2_x86_64.whl` (run [25419656616](https://github.com/carrickcheah/agentgc/actions/runs/25419656616), 2026-05-06T06:17:55Z). Pipeline: `maturin build --auditwheel=skip` produces a raw wheel preserving uniffi-bindgen output, then `auditwheel repair --plat musllinux_1_2_x86_64` runs inside Alpine 3.19 (with `musl-dev` installed) to bundle libgcc_s correctly. Five iterations (commits `d33311d` → `b482629` → `fc4d05c` → `46b3ca6` → `0a3a230`) — each one cited the specific failed run that motivated it. End-to-end validated: `pip install agentgc==0.0.3` on Alpine 3.19 resolves the musllinux wheel and imports cleanly with `__version__ == "0.0.3"`. Transcript: [`docs/validation/2026-05-06-pypi-musl-quickstart.md`](docs/validation/2026-05-06-pypi-musl-quickstart.md). (Superseded by v0.0.4 which adds aarch64.)

### Self-hosted runner requirement (M9b-E)

The build + publish workflows now use `runs-on: [self-hosted, Linux, X64]`. A self-hosted runner with those labels must be registered on `carrickcheah/agentgc`. Mirrors the `azure-vm-runner` pattern used by `carrickcheah/ai-contact-bun`. Registration steps live in [`docs/plans/M9b-execution-detail.md`](docs/plans/M9b-execution-detail.md) §"Self-hosted runner".
- [x] **M9b-F** — `bun add agentgc@0.0.2` verified on Linux x64 (Azure VM); doc at [`docs/validation/2026-05-05-bun-quickstart.md`](docs/validation/2026-05-05-bun-quickstart.md)

## Rename to memgc (planned, v0.1.0)

Branding pivot: `agentgc` → `memgc` across crate name, PyPI package, npm
package, and Python module. Schema unchanged. Existing data on disk is
fully compatible — only the import surface changes. Install becomes
`uv add memgc` / `cargo add memgc` / `npm install memgc`. The `agentgc`
names on PyPI / npm / crates.io are deprecated.

- [WIP] **Rename-A** — Core code rename (`agentgc` crate → `memgc` crate, module imports, public API surface)
- [WIP] **Rename-B** — README + quickstart snippets updated to `memgc`
- [WIP] **Rename-C** — `Cargo.toml` / `pyproject.toml` / `package.json` package metadata flipped to `memgc`
- [x] **Rename-D** — `CHANGELOG.md` entry + progress doc note (this section) recording the rename milestone
- [ ] **Rename-E** — Publish `memgc@0.1.0` to PyPI + npm + crates.io; mark `agentgc` deprecated on each registry

---

## Done definition (cumulative)

Five bundle done-definitions checked when:
- [x] M8b — vector retrieval ships with ~200 tests passing (actual: 268)
- [x] LongMemEval R@5 reported honestly in `docs/validation/2026-05-05-longmemeval-held-out.md` (R@5=0.984, n=450)
- [x] M9 — `uv add agentgc` works on macOS + Linux + Windows; verified via fresh-venv install in `docs/validation/2026-05-05-python-quickstart.md`
- [x] Local UI — `agentgc-ui --storage sqlite://path` boots and all 5 views render correctly (verified via chrome-in-claude browser screenshots; UI-E)
- [x] M9b — `bun add agentgc@0.0.2` works on Linux x64 (verified 2026-05-05 on Azure VM `ai-contact-vm`); placeholder gone, real `AgentGC` exported. macOS / Windows / Linux-aarch64 / Linux-musl deferred to M9.1.

The original M8b → UI bundle output `DONE` once all four bundle definitions were met. The active Ralph loop targets M9b only — when every M9b sub-phase above is `[x]` or `[INTENTIONAL-DEVIATION]` AND the M9b done-definition is met AND every commit is pushed, output exactly:

```
<promise>M9b DONE</promise>
```
