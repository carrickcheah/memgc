# Ralph Task: Execute M8b → LongMemEval → M9 → Local UI bundle

Execute the bundled roadmap in `docs/plans/M8b-M9-LongMemEval-LocalUI.md` end-to-end. Four milestones, executed sequentially in this order: M8b, then LongMemEval, then M9, then Local UI. Within each milestone, execute every sub-phase in the order documented in the plan.

## Progress tracking

Maintain `ROADMAP_PROGRESS.md` at the repo root as the single source of truth for state across iterations.

On iteration 1, generate `ROADMAP_PROGRESS.md` from the plan: every sub-phase from M8b-A through UI-E listed as `[ ]`, grouped by milestone, in execution order.

Markers:
- `[ ]` not started
- `[WIP]` in progress
- `[x]` complete and pushed
- `[BLOCKED]` with one-line reason
- `[INTENTIONAL-DEVIATION]` with one-line reason

Update `ROADMAP_PROGRESS.md` at the start and end of every sub-phase, and commit that update with the phase work.

## Per-phase workflow

Repeat for every sub-phase, in order:

1. Mark the sub-phase `[WIP]` in `ROADMAP_PROGRESS.md`.
2. Re-read the relevant section of `docs/plans/M8b-M9-LongMemEval-LocalUI.md` to refresh scope, files touched, and done-when criteria.
3. Implement only what this sub-phase specifies. Do not bleed into the next sub-phase.
4. Code-simplify: remove dead code, collapse duplication, clarify naming, match surrounding idioms.
5. Code-review: read your own diff critically — edge cases, error handling, trait bounds, async correctness, test coverage, no leaked secrets, no `console.log` / `dbg!` / `println!` debugging left behind.
6. Run locally and ensure ALL pass:
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - For Python phases M9-*: also `maturin develop` and `python -c "import agentgc"` smoke test, plus any pytest in `agentgc-bindings`.
   - For UI phases UI-B onward: also `bun run build` and axum-test integration tests.
7. If anything fails: fix, re-review, re-run from step 4. Do not advance until all gates are green.
8. Verify the sub-phase done-when criteria from the plan are actually met. If not, fix before advancing.
9. Write a clear conventional commit message scoped to this single sub-phase. Examples: `feat(retrieve): M8b-E hybrid recall via tokio::join`, `docs(adr): M8b-A Q7 sqlite vector strategy`, `build(py): M9-B cibuildwheel matrix`.
10. Commit and push.
11. Mark the sub-phase `[x]` in `ROADMAP_PROGRESS.md` and commit that update.
12. Only then move to the next sub-phase.

## Milestone-level gates

After M8b-G (final M8b sub-phase): full workspace must be green and ~200 tests passing per the plan. Do not start LongMemEval until that is true.

**BENCHMARK INTEGRITY GATE — non-negotiable, applies to LongMemEval phases:**

- LME-B tunes only on the dev 50 questions in `lme_split_50_450.json`. Read only those 50.
- LME-C touches the held-out 450 exactly ONCE, with the locked `RetrieveConfig` from LME-B. If `RetrieveConfig` is modified after LME-C runs, the held-out score is contaminated and must be discarded. Mark LME-C `[BLOCKED]` with reason `config changed post-held-out, score contaminated` and stop the LongMemEval milestone.
- Never read the held-out 450 during LME-A or LME-B. Audit your own file reads in LME-C and confirm in the commit message.

After LME-D: LongMemEval R@5 must be reported truthfully in `docs/validation/<date>-longmemeval-held-out.md` before starting M9.

M9 and Local UI run sequentially in this loop — M9 first, then UI. Not in parallel.

## Constraints

- Never combine sub-phases in one commit.
- Never skip the test/lint/typecheck gate, even for trivial doc changes. At minimum run cargo fmt and clippy.
- ADR sub-phases — M8b-A Q7/Q8/Q9, plus any Q10/Q11 that surface in M9 — must be written as actual ADR files committed to `docs/decisions/` before dependent code phases start. The plan lists ADRs as Pending; flip them to locked by writing the ADR file with the default lean documented in the plan, unless the implementation reveals the default lean is wrong, in which case document the deviation in the ADR itself.
- If a sub-phase is genuinely blocked — upstream API down, dependency unavailable, ambiguous requirement the plan does not resolve — mark it `[BLOCKED]` with a one-line reason in `ROADMAP_PROGRESS.md` and continue to the next sub-phase that is not transitively blocked. Do not stall.
- Do not modify the plan document `docs/plans/M8b-M9-LongMemEval-LocalUI.md`. It is read-only input. If a discrepancy between plan and reality emerges, log it in `ROADMAP_PROGRESS.md` as `[INTENTIONAL-DEVIATION]` with reason.

## Completion

When every sub-phase in `ROADMAP_PROGRESS.md` is `[x]` or `[INTENTIONAL-DEVIATION]`, the four bundle done-definitions from the plan are met, and every commit is pushed, output exactly: DONE

The four done-definitions:
- M8b ships with ~200 tests passing
- LongMemEval R@5 published in validation doc
- `uv add agentgc` works on macOS, Linux, Windows
- `agentgc-ui` boots and renders all 5 views
