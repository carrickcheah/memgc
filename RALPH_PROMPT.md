# Ralph Task: Execute Option C — M9c (crates.io) + M9.1-Windows

After M9b shipped (`agentgc@0.0.2` live on npm; all 4 workflows on Azure self-hosted; `<promise>M9b DONE</promise>` already output), the user picked Option C from my recommendation: continue with M9c (crates.io publish) and M9.1-Windows (provision a Windows VM, ship Windows binaries for npm + PyPI).

**Authoritative plan documents:**
- M9b (shipped): [`docs/plans/M9b-execution-detail.md`](docs/plans/M9b-execution-detail.md)
- M9c + M9.1-Windows scope: this prompt + the task list (`TaskList`)

User pre-authorization: **proceed through every sub-phase without prompting for confirmation**, including:
- crates.io first publish (irreversible — yank-not-delete)
- Azure VM provisioning (~$30-100/mo with Sponsorship subscription)
- npm umbrella → sub-package switch + new platform package names
- PyPI v0.0.2 publish (with Linux + Windows wheels; macOS stays on v0.0.1)

The user typed "approve" earlier when I laid out the M9b options; treat the `/ralph-loop:ralph-loop` invocation with `to continue option c` as continued approval to execute Option C end-to-end.

## Scope (matches the 9 TaskCreate entries)

### M9c — crates.io
- M9c-A — Cargo.toml publishability audit + cargo publish --dry-run
- M9c-B — First publish of agentgc-core@0.0.2 to crates.io (needs API token)
- M9c-C — Configure crates.io trusted publisher for subsequent CI publishes
- M9c-D — README quickstart adds `cargo add agentgc-core`

### M9.1-Windows — Windows VM + Windows binaries
- M9.1-W-A — Provision Azure Windows VM via `az` CLI (subscription: Microsoft Azure Sponsorship)
- M9.1-W-B — Toolchain on Windows VM + register `agentgc-windows-runner` (labels: self-hosted, Windows, X64)
- M9.1-W-C — Switch npm distribution to platform sub-packages (umbrella → optionalDependencies + per-triple packages); configure trusted publishers
- M9.1-W-D — Add Windows job to build-python-wheels.yml + publish v0.0.2 wheels (Linux + Windows; macOS stays on v0.0.1)
- M9.1-W-E — Fresh-install validation on Windows VM (bun + uv); document at `docs/validation/`

## Progress tracking

`ROADMAP_PROGRESS.md` is the source of truth. Append a `## M9c — crates.io publish` block and a `## M9.1 — Windows + extended platforms` block. Update before/after each sub-phase.

`TaskList` (the in-session task tracker) mirrors the same sub-phases. Mark `in_progress` → `completed` as work proceeds.

## Per-phase workflow

1. Re-read this prompt + the task list to refresh state.
2. Mark sub-phase `[WIP]` in `ROADMAP_PROGRESS.md` + `in_progress` in TaskList.
3. Execute. Each sub-phase is one commit when possible.
4. Run gates: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --no-run`. For workflow changes, validate YAML.
5. If gates green: write a Conventional Commit message scoped to that sub-phase. **No `Co-Authored-By` trailer.** Commit + push.
6. Mark `[x]` + `completed`. Move on.

## Hard rules (still apply from M9b)

- `uv` not `pip` for Python project mode
- `bun` not `bunx`/`npm install`/`pnpm`
- No Co-Authored-By in any commit message
- Image assets in `docs/images/`
- ADRs go in `docs/decisions/` if a substantive decision needs locking

## Constraints specific to this loop

- **Max iterations: 30.** If we haven't completed all 9 sub-phases by iteration 30, output a final state summary instead of `<promise>...</promise>`. The Ralph runtime is configured "unlimited" but we self-cap.
- **Irreversible operations get one chance.** Once `agentgc-core@0.0.2` ships to crates.io it cannot be unpublished — only yanked. Verify with `--dry-run` first; first-publish gates: name available (✓), Cargo.toml metadata complete (✓), license file present (✓), repo public (✓).
- **Azure provisioning: pick the cheapest viable SKU.** Standard_D2s_v5 (2 vCPU, 8GB, ~$70/mo) is enough for a Windows compile job. Auto-shutdown nightly. Use existing resource group + region as `ai-contact-vm`.
- **macOS stays deferred.** No Mac VMs in this loop. macOS Apple Silicon + Intel are M9.2 (or further). Don't touch them.

## Completion

When all 9 sub-phases above are `[x]` AND the published artifacts verify (`cargo search agentgc-core`, `npm view agentgc@0.1.0`, `pip show agentgc==0.0.2`) AND all commits are pushed, output exactly:

```
<promise>M9c+W DONE</promise>
```

If we hit iteration 30 without full completion, output a `<promise>M9c+W STATUS: <summary>` style status instead — but only if everything in that summary is genuinely true.
