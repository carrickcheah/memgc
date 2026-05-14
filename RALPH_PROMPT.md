# memgc — Phased Bug-Fix Loop

You are working on the **memgc** Python agentic memory library. A 10-agent code audit surfaced ~50 findings across 11 audit slices. This file is the executable plan.

**Repository root:** `/Users/carrickcheah/Project/root_ai/memgc/`
**Active code:** `memgc-py/`
**Project rules:** see `CLAUDE.md`

---

## Each iteration — DO THIS FIRST

1. **Re-read `CLAUDE.md`** (rules can drift between iterations).
2. **Re-read this file** (the plan can be updated).
3. **Diagnostic snapshot** — run in parallel:
   - `cd memgc-py && uv run pytest -q` — must be clean before starting any phase
   - `uv run ruff check src/ tests/ examples/`
   - `uv run mypy src/memgc`
   - `git log --oneline -20` — identify completed phases by commit-message marker
4. **Identify the next undone phase** by reading the **Progress Tracker** below and verifying against git log markers (`chore(phase-N):` / `feat(phase-N):` / `fix(phase-N):` prefix).
5. **Execute exactly ONE phase per iteration.** Do not bundle phases.
6. **Validate before commit** (pytest + ruff + mypy all clean).
7. **Commit** with the conventional commit message specified in the phase. **No Co-Authored-By trailer** (per CLAUDE.md).
8. **If a bench checkpoint is required**, kick it off in the background AT THE END of the iteration (next iteration will read the result).
9. **Stop.** The next loop iteration picks up from here.

---

## Project rules (the ones easy to violate — re-read every iteration)

- **No dead code.** Wire it or delete it. Single `# type: ignore` is a smell.
- **One public method per category.** No `mode=` variants. No `*_v2` siblings.
- **`uv` only.** Never `pip`, never `bunx`, never `npm`.
- **Power first.** Recommend strongest method even if expensive. The user opts into cheap variants.
- **Default reply ≤ 2 sentences.** Tabular form is fine when needed.
- **Live monitor command on every long test/bench launch:** `tail -f <absolute log path>`.
- **Bench output must report Tokens + Latency** (in/out/total + p50/p95).
- **Conventional Commits, no AI co-author trailer.**
- **Test runs save report to `docs/logs/`.**

---

## Progress tracker

A phase is **done** if a commit with its marker exists on the current branch.

- [ ] **Phase 0** — Rust workspace removal — marker: `chore(rust)`
- [ ] **Phase 1** — Silent-failure visibility — marker: `feat(visibility)`
- [ ] **Phase 1-bench** — full 81-Q run — file: `docs/logs/conv1-full-*-phase1.md`
- [ ] **Phase 2** — Pipeline correctness (12 fixes) — marker: `fix(pipeline)`
- [ ] **Phase 2-bench** — full 81-Q — file: `docs/logs/conv1-full-*-phase2.md`
- [ ] **Phase 3** — Storage + retrieval correctness (9 fixes) — marker: `fix(storage)`
- [ ] **Phase 3-bench** — full 81-Q — file: `docs/logs/conv1-full-*-phase3.md`
- [ ] **Phase 4** — LLM client + embedder correctness (7 fixes) — marker: `fix(llm)`
- [ ] **Phase 5** — Bench integrity (4 fixes) — marker: `fix(bench)`
- [ ] **Phase 6** — Cleanup, tests, docs (11 fixes) — marker: `chore(cleanup)`
- [ ] **Phase 7** — Final 81-Q bench — file: `docs/logs/conv1-full-*-final.md`

---

## Phase 0 — Rust workspace removal

**Why:** user is Python-only. `rust-now/` is 23GB and the source of stale doc claims (M7a/M8a features that exist in Rust but were advertised as if shipping in Python).

**Pre-conditions:** clean working tree, all tests passing.

### Steps

| # | Action | Detail |
|---|---|---|
| 0.1 | Move `.env` | `cp /Users/carrickcheah/Project/root_ai/memgc/rust-now/.env /Users/carrickcheah/Project/root_ai/memgc/.env` |
| 0.2 | Verify `.gitignore` contains `.env` | Add line if missing |
| 0.3 | Edit `memgc-py/src/memgc/llm/azure_openai.py:21` | Change `parents[3].parent / "rust-now" / ".env"` → `parents[3] / ".env"` |
| 0.4 | Edit `memgc-py/src/memgc/embedding/openai.py:19` | Same pattern as 0.3 |
| 0.5 | Edit `memgc-py/src/memgc/memgc.py:51,58` docstrings | "rust-now/.env" → ".env" |
| 0.6 | Verify env loading still works | `cd memgc-py && uv run python -c "from memgc.llm.azure_openai import AzureOpenAIClient; AzureOpenAIClient.from_env()"` should not raise |
| 0.7 | Delete `rust-now/` | `git rm -rf rust-now/` (then `rm -rf` the working copy if untracked target/ remains) |
| 0.8 | Strike Rust sections from `CLAUDE.md` | Remove "Rust workspace" / "rust-now" / "M7a" / "M8a" / "OpenAIClient" / "DeepSeekClient" mentions; rewrite "Architecture" + "Workspace layout" tables to Python-only |
| 0.9 | Strike Rust sections from `README.md` | Same scope as CLAUDE.md |

### Validation
```bash
cd memgc-py
uv run pytest -q                                   # 42/42
uv run ruff check src/ tests/ examples/             # clean
uv run mypy src/memgc                               # clean
grep -rn "rust-now\|rust_now\|MemGC::" src/ tests/ examples/ ../CLAUDE.md ../README.md  # only matches in this RALPH_PROMPT.md OK
```

### Commit
```
chore(rust): remove parked Rust workspace; .env now at repo root
```

---

## Phase 1 — Silent-failure visibility

**Why:** 7 silent `except` blocks in `agent/prism.py` + `extract.py` mask LLM/parse/runtime failures as benign defaults. Without trace counters we can't tell which fixes lift accuracy vs which fall into the silent abyss.

**Fix pattern:** every silent except clause adds a `trace["parse_failures"][label] += 1` counter and a stderr warning, but **keeps falling back** (Phase 2 changes the fallback semantics where needed).

### Steps

| # | File:line | Bug | Fix |
|---|---|---|---|
| 1.1 | `agent/prism.py:289-294` | Analyzer JSONDecodeError → `return []` sub_qs silently | Add counter + `_log` warning; still return `[]` |
| 1.2 | `agent/prism.py:516-520` | Verifier malformed JSON → silent default to PASS | Add counter + warning; still default to PASS in Phase 1 (Phase 2 flips to REGENERATE) |
| 1.3 | `agent/prism.py:551-560` (`_parse_keep`) | Selector JSON fail → returns `fallback` silently | Add counter + warning |
| 1.4 | `agent/prism.py:562-584` (`_parse_keep_and_probe`) | Adder JSON fail | Add counter + warning |
| 1.5 | `agent/prism.py:431` | Generator empty masked by `or NOT_ANSWERABLE` | Add `trace["generator_empty"] = True` flag and warning when content is empty before fallback |
| 1.6 | `agent/prism.py:367-371` | Reranker `except Exception` silent fallback | Replace with `except (ImportError, RuntimeError, ValueError)`. Log unconditionally (not gated on `verbose`). Set `trace["reranker_failed"] = True` |
| 1.7 | `agent/prism.py:453-457` | Self-consistency `except Exception` swallows everything | Narrow to `(TimeoutError, ConnectionError, JSONDecodeError, RuntimeError)`. Log per failure. Bare `Exception` re-raises |
| 1.8 | `extract.py:108-111` | `sqlite3.IntegrityError: continue` drops facts silently | Add counter + warning. Re-raise everything that's not the known UNIQUE-on-`hash` collision |

### Trace JSON additions
Each PrismAgent answer should write to its trace:
```json
{
  "parse_failures": {"analyzer": 0, "selector": 0, "adder": 0, "verifier": 0},
  "generator_empty": false,
  "reranker_failed": false,
  "self_consistency_failures": 0
}
```

### Validation
```bash
uv run pytest -q
uv run ruff check src/ tests/ examples/
uv run mypy src/memgc
# Smoke: run 3 Qs and inspect trace JSON has the new fields
uv run python examples/locomo_conv1.py --skip-ingest --limit 3 --verbose --trace-dir /tmp/memgc-traces-p1
test -f /tmp/memgc-traces-p1/q01.json && grep -q "parse_failures" /tmp/memgc-traces-p1/q01.json
```

### Commit
```
feat(visibility): instrument silent failures with trace counters
```

### Bench checkpoint (Phase 1-bench)
After commit, run full 81-Q in background:
```bash
cd memgc-py
rm -f /tmp/memgc-py-locomo1.log && rm -rf /tmp/memgc-traces-phase1
uv run python examples/locomo_conv1.py --skip-ingest --verbose --trace-dir /tmp/memgc-traces-phase1 2>&1 | tee /tmp/memgc-py-locomo1.log &
```
Live monitor: `tail -f /tmp/memgc-py-locomo1.log`

On completion, save report to `docs/logs/conv1-full-<date>-<NofM>-phase1.md` including parse_failure counts aggregated from traces.

---

## Phase 2 — Pipeline correctness

**Why:** the actual accuracy bugs identified in audits #1-#3 (verifier-PASS-on-malformed, evidence-floor-poisoning, prompt/code mismatch). Biggest expected lift: **+3 to +6 Qs.**

### Steps

| # | File:line | Bug | Fix |
|---|---|---|---|
| 2.1 | `agent/prism.py:516-520` | Verifier malformed JSON → PASS (silent miss) | Default to `{"verdict": "REGENERATE", "fix_hint": "verifier parse failure"}` so wrong answers get a retry |
| 2.2 | `agent/prism.py:222-228` | Evidence floor pulls probe-appended (unranked) memories at end of pool | Snapshot the reranker-ranked pool BEFORE any probe additions. Floor pulls from snapshot, not the post-probe `pool`. Probed memories enter via Selector/Adder, never the floor. |
| 2.3 | `agent/prism.py:174` | `i` shadowed in list comp | Rename inner var to `mid` |
| 2.4 | `agent/prism.py:258` | Verifier REGENERATE trace records "REGENERATE" as final | After successful regeneration, set `trace["verifier_verdict"] = {"verdict": "PASS", "regenerated": True, "fix_hint": <orig hint>}` |
| 2.5 | `agent/prompts.py` SELECTOR_PROMPT | Says "5-15 kept" but code has `min_evidence=5` floor | Add line: "Keep at least 5 — anything fewer auto-pads from reranker top. Keep YOUR choices, not theirs." |
| 2.6 | `agent/prompts.py` ANALYZER_PROMPT (line ~73) | `date_range` emitted but never read | Drop from emit spec; remove from example JSON. Saves 50-100 tokens/Q × 81 Qs. |
| 2.7 | `agent/prompts.py` ADDER_PROMPT (line ~183) | Two JSON shapes shown side-by-side could confuse LLM | Merge to one canonical example: `{"keep": [...], "probe": "..."}` (probe optional, omit when not used) |
| 2.8 | `agent/prompts.py` ANSWER_PROMPT | Verifier `fix_hint` prefixed before body but not in template | Add `{feedback_section}` placeholder; populate when feedback non-empty; instruct LLM to address feedback explicitly |
| 2.9 | `agent/prism.py:490-501` (`_vote`) | Tie-breaking on cluster size is order-dependent (non-reproducible) | Tie-break on total token count of cluster (`sum(len(_tokens(c)) for c in cluster)`) — prefer the more-informative cluster |
| 2.10 | `agent/prism.py:454` | ThreadPoolExecutor timeout doesn't cancel futures (semaphore leak) | On timeout, call `executor.shutdown(wait=False, cancel_futures=True)` |
| 2.11 | `agent/prism.py:143` | Dead trace field `trace["pool"]` (unused, bloats traces) | Gate behind `if self.verbose:` — keeps it for live debugging, drops it for production |
| 2.12 | `agent/prism.py:11-13` | Header docstring says "Total LLM calls = 8" — actual is 1+6+7+1 ≈ 15 | Update to: "Total LLM calls per question: 1 Analyzer + 6 Selector/Adder + 7 Generator (N=7 self-consistency) + 1 Verifier ≈ 15 (+1 if verifier triggers regen)" |

### Validation
```bash
uv run pytest -q
uv run ruff check src/ tests/ examples/
uv run mypy src/memgc
uv run python examples/locomo_conv1.py --skip-ingest --limit 5 --verbose --trace-dir /tmp/memgc-traces-p2-smoke
```

### Commit
```
fix(pipeline): verifier-fallback, evidence-floor source, prompt-code parity
```

### Bench checkpoint (Phase 2-bench)
Full 81-Q. Save to `docs/logs/conv1-full-<date>-<NofM>-phase2.md`. Compare phase1-bench vs phase2-bench delta. Expected: **+3 to +6 Qs**.

If phase2-bench < phase1-bench by >2 Qs, revert this phase and diagnose before continuing.

---

## Phase 3 — Storage + retrieval correctness

**Why:** dreaming crash bug + sqlite-vec query bug + entity edge correctness.

### Steps

| # | File:line | Bug | Fix |
|---|---|---|---|
| 3.1 | `dreaming.py:30` | `datetime.fromisoformat(naive_iso)` subtracted from UTC-aware → TypeError on legacy rows | If `tzinfo is None`, `.replace(tzinfo=UTC)`; else use as-is |
| 3.2 | `storage.py:377-384` (`search_vec`) | sqlite-vec KNN `WHERE` clause cannot carry JOIN predicates; archived/speaker filter may not apply | Restructure: vec KNN in CTE, JOIN+filter outside. Test both that archived rows don't leak AND speaker filter applies. |
| 3.3 | `storage.py:155-185` | Backfill not in single transaction (partial-state on crash) | Wrap entity backfill + memory_entity backfill + entity_edge backfill in explicit `BEGIN`/`COMMIT` |
| 3.4 | `storage.py:260-263` | `_link_entities` silently `continue`s when entity row not found | Should never happen given preceding `INSERT OR IGNORE`; if it does, log warning (it's a real bug) |
| 3.5 | `memgc.py:193` | Verify `expand_entities_via_edges` includes seeds | Code already does; add a test asserting the invariant. |
| 3.6 | `entity.py:88-90` | Regex misses all-caps tokens (NYC, USA, AI) | Add `\b[A-Z]{2,6}\b` alternation guarded by deny-list (`AI`, `USA`, `UK`, `NYC` extract; `AKA`, `FYI`, `TBD` denied) |
| 3.7 | `entity.py:185` | Mixed-case dedup asymmetry | Always normalize `seen` insertions to `.lower()` |
| 3.8 | `entity.py:128` | Dead `_classify` quoted branch (delimiters already stripped before _classify is called) | Remove the dead branch |
| 3.9 | `extract.py:106-107` | `memory.speaker` not normalized → "Jon" vs "jon" create phantom duplicate person entities | Apply `.strip()` before prepending; consider `.title()` for case-consistency. Document the rule. |

### Validation
```bash
uv run pytest -q                                   # need to add a dreaming test that triggers naive datetime path
uv run ruff check src/ tests/ examples/
uv run mypy src/memgc
uv run python -c "from memgc import MemGC; mc = MemGC.open('/tmp/memgc-py-locomo1.db'); print(mc.dreaming())"
```

### Commit
```
fix(storage): dreaming timezone crash, search_vec WHERE clause, backfill atomicity
```

### Bench checkpoint (Phase 3-bench)
Full 81-Q. Expected: **+1 to +2 Qs** (cleaner vec results).

---

## Phase 4 — LLM client + embedder correctness

**Why:** correctness fixes that don't directly raise accuracy but prevent silent regressions.

### Steps

| # | File:line | Bug | Fix |
|---|---|---|---|
| 4.1 | `llm/azure_openai.py:85` | `max_completion_tokens` unconditional (breaks gpt-4o etc.) | Use `max_completion_tokens` only inside `_is_reasoning_model()`; use `max_tokens` otherwise |
| 4.2 | `llm/azure_openai.py:101-117` | Streaming token zero-out on missing usage chunk | If usage missing, fall back to tiktoken estimate; log warning |
| 4.3 | `llm/azure_openai.py:122` | `_is_reasoning_model()` brittle for arbitrary deployment names | Add `MEMGC_REASONING_MODEL` env override (authoritative); prefix check is fallback |
| 4.4 | `embedding/openai.py:57` | `embed()` no batch-size cap → 400 at scale | Chunk inputs in batches of ≤512; concatenate results |
| 4.5 | `embedding/openai.py:67` | `embed_one("")` not guarded | Return `[0.0] * EMBEDDING_DIM` for empty input |
| 4.6 | `consolidate.py:38` | Raw LLM YAML returned without parse validation | `yaml.safe_load(raw)` to validate; raise `ValueError` with descriptive message on malformed YAML |
| 4.7 | `consolidate.py:36-37` | Empty messages silently returns "" | Raise `ValueError("messages must not be empty")` |

### Validation
```bash
uv run pytest -q                                   # add tests for embed_one(""), batch chunking, malformed YAML
uv run ruff check src/ tests/ examples/
uv run mypy src/memgc
```

### Commit
```
fix(llm): max_tokens vs max_completion_tokens, embedder batch cap, YAML validation
```

(No bench checkpoint — these are correctness fixes with no expected accuracy impact.)

---

## Phase 5 — Bench integrity

**Why:** make sure the next bench measures what we think it measures.

### Steps

| # | File:line | Bug | Fix |
|---|---|---|---|
| 5.1 | `examples/locomo_conv1.py:269` | `--qids` overwrites trace files (uses filtered loop index) | Use the original (unfiltered) Q index for trace filenames so reruns don't clobber |
| 5.2 | `examples/locomo_conv1.py:196-198` | Judge LLM tokens not counted | Wrap judge in `TokenTracker`; report judge tokens separately AND fold into total cost |
| 5.3 | `examples/locomo_conv1.py:97-125` | Reranker + embedder tokens not tracked | Wrap embedder/reranker in trackers; report separately |
| 5.4 | `examples/locomo_conv1.py:295-301` | Per-Q console output truncates gold/pred to 40 chars | Bump to 100 chars (or full text in --verbose) |

### Validation
```bash
uv run python examples/locomo_conv1.py --skip-ingest --limit 3 --verbose --trace-dir /tmp/memgc-traces-p5
ls /tmp/memgc-traces-p5/  # filenames should reflect original Qids, not loop index
```

### Commit
```
fix(bench): preserve trace filenames, count judge tokens, wider per-Q console
```

---

## Phase 6 — Cleanup, tests, docs

**Why:** delete dead code, add the 5 missing tests, fix doc drift.

### Steps

| # | Action |
|---|---|
| 6.1 | Delete 0-byte files: `git rm src/memgc/recall.py src/memgc/agent/tools.py src/memgc/llm/openai.py src/memgc/llm/deepseek.py` |
| 6.2 | Update `CLAUDE.md` and `README.md`: remove `MemGC::history()`, prompt-injection rejection, `<relevant-memories>` tag wrapping claims (Rust-only features that don't exist in Python). **Default: strike.** |
| 6.3 | Add test: `tests/test_storage_speaker_entity.py` — assert that opening a DB with speaker-only memories backfills `memory_entity` rows |
| 6.4 | Add test: `tests/test_storage_edges.py` — assert co-occurrence edges derived from `memory_entity` after backfill |
| 6.5 | Add test: `tests/test_storage_expand.py` — assert `expand_entities_via_edges` includes seeds AND 1-hop neighbors |
| 6.6 | Add test: `tests/test_prism_evidence_floor.py` — pool with 6+ memories, Selector/Adder keep 1, assert `answer.memories` ≥ 5 |
| 6.7 | Update `tests/test_prism.py:268-297` (`test_prism_probe_widens_pool`) to assert probed memory ID appears in next iter's selector prompt (currently only asserts call count) |
| 6.8 | Define `Reranker` Protocol in `rerank.py`; update `MemGC.__init__` and `reranker` property to type as `Reranker \| None`; drop `# type: ignore` at `prism.py:368` |
| 6.9 | Hoist magic numbers to module-level named constants in `agent/prism.py`: `_PROBE_K = 5`, `_MIN_EVIDENCE_FLOOR = 5`, `_POOL_CAP_MIN = 120`, `_RERANK_TOP_K_MAX = 80` (each with one-line rationale comment) |
| 6.10 | Rename `mc.storage` → `mc._storage`. Add `_known_speakers()` helper on Storage if PrismAgent needs it (replaces raw `self.mc.storage.conn.execute` at `prism.py:297`) |
| 6.11 | Export `Status` Literal from `__init__.py` |

### Validation
```bash
uv run pytest -q                                   # 47/47 (added 5 tests)
uv run ruff check src/ tests/ examples/
uv run mypy src/memgc
grep -rn "MemGC::history\|relevant-memories\|prompt-injection" CLAUDE.md README.md  # 0 matches
ls src/memgc/recall.py src/memgc/agent/tools.py src/memgc/llm/openai.py src/memgc/llm/deepseek.py 2>&1  # all 4 should be "No such file"
```

### Commit
```
chore(cleanup): delete dead files, fix doc drift, add 5 critical tests
```

---

## Phase 7 — Final 81-Q bench

After all phases done, run the full bench, save the report, compare to v0.3 baseline (60/81 = 74.1%).

```bash
cd memgc-py
rm -f /tmp/memgc-py-locomo1.log && rm -rf /tmp/memgc-traces-final
uv run python examples/locomo_conv1.py --skip-ingest --verbose --trace-dir /tmp/memgc-traces-final 2>&1 | tee /tmp/memgc-py-locomo1.log &
```

Live monitor: `tail -f /tmp/memgc-py-locomo1.log`

On completion, save **`docs/logs/conv1-full-<date>-<NofM>-final.md`** with:
- FINAL block (overall + per-category)
- Comparison table vs v0.3 baseline
- Aggregate parse_failure counts from traces (Phase 1 instrumentation)
- Token + latency numbers (Phase 5 instrumentation now correct)

### Success criteria

- **65+/81** : declare success, output the completion promise.
- **60-64/81** : matches baseline within noise; document and ship.
- **<60/81** : regression. Read traces, identify which phase regressed, revert that phase only.

---

## Completion promise

Output **EXACTLY** this string (and nothing else for that turn) only when:
1. All 7 phases are committed (git log contains all 7 phase markers above), AND
2. `docs/logs/conv1-full-*-final.md` exists, AND
3. The final bench overall score is ≥60/81 (no regression vs v0.3 baseline).

```
ALL_PHASES_COMPLETE — final bench saved to docs/logs/, no regression
```

If any of the three conditions are false, do NOT output the completion promise. Continue working from the next undone phase.

---

## Failure handling

- **Test regression:** if pytest fails after a phase, revert the phase commit (`git reset --hard HEAD~1`) and re-attempt with smaller scope.
- **Bench regression > 2 Qs:** revert the phase, document in `docs/logs/conv1-full-*-phaseN-REGRESSED.md`, skip to next phase.
- **Stuck on a single sub-step for 3 iterations:** mark it `[BLOCKED]` in the Progress Tracker above (edit this file), commit the marker as `chore(plan): mark <step> blocked`, and continue with the next sub-step.

---

## Don't

- **Don't bundle phases.** One phase per iteration. Smaller commits = easier revert.
- **Don't skip the diagnostic snapshot.** A phase started on a broken tree compounds problems.
- **Don't add `Co-Authored-By` trailers.** Per CLAUDE.md.
- **Don't use `pip` / `npm` / `bunx`.** `uv` only.
- **Don't add new public methods.** Fold into the existing 5.
- **Don't introduce `mode=` variants.** PRISM is the one path.
- **Don't fabricate bench numbers.** Always cite the actual log line.
