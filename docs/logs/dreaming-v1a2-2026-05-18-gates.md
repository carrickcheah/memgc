# dreaming() v1.0a2 — LoCoMo conv-1 Production Gate Report

**Status:** ❌ FAIL — do NOT push (see verdict below)
**Bench log:** [`dreaming-v1a2-2026-05-18-locomo81.log`](dreaming-v1a2-2026-05-18-locomo81.log)
**Per-Q breakdown:** [`dreaming-v1a2-2026-05-18-locomo81-breakdown.md`](dreaming-v1a2-2026-05-18-locomo81-breakdown.md)

---

## Spec gate criteria (from `2026-05-16-agentic-dreaming-design.md` §11)

| Gate | Target |
|---|---|
| **1.** | Overall score delta vs no-dream baseline ≥ **−2 pt** (~73/81) |
| **1a.** | No category drops > **5 pp** |
| **2.** | Default-gate archives ≥ **30 / 1000** cold rows |
| **3.** | Per-Q latency Δ vs no-dream ≤ **+20%** |
| **4.** | Bench script runs clean (no crash on FINAL) |

Baseline = v0.4 no-dream 73/81 ([`conv1-full-2026-05-15-batch3.log`](conv1-full-2026-05-15-batch3.log)):
multi-hop 9/11 (81.8%), temporal 26/26 (100%), single-hop 38/44 (86.4%), p50 70.98s.

---

## Bench run note — Azure transient outage

Between **Q57 and Q67**, Azure OpenAI returned `APIConnectionError` on every call (both
generation and judge). The 4-attempt backoff retry exhausted, and 11 consecutive
questions were scored WRONG with 0 tokens (`(error: Connection error.)`). The bench
recovered at Q68. Both gate evaluations below are presented:

- **Full run (81 Qs)** — includes the outage damage; this is what `=== FINAL ===` reports
- **Clean subset (70 Qs)** — excludes Q57-Q67; gate 1 thresholds rescaled to percentage points (`90.1 − 2.47pp = 87.6%`) to keep the same severity bar

---

## Results — Full run (=== FINAL === verbatim)

```
=== FINAL ===
Overall: 59/81 (72.8%)
  multi-hop  7/11 (63.6%)
  temporal   26/26 (100.0%)
  single-hop 26/44 (59.1%)
Tokens (per Q):  in=50550  out=4128  total=54678
Latency (per Q): p50=86.53s  p95=183.09s
Elapsed: 9478.6s
Dream:   archived 27/972 (2.8%) after backdating 486 memories by 250d (merged=7 promoted=836 seed=42)
```

### Gate-by-gate verdict — Full

| Gate | Target | v1.0a1 (failed) | v1.0a2 — full | Pass? |
|---|---|---|---|---|
| 1. Overall Δ ≥ −2 pt | ≥ 71/81 | 68/81 (−5) ❌ | 59/81 (−14) | ❌ |
| 1a. No category > 5 pp drop | each ≥ baseline − 5 pp | single-hop −9.1pp ❌ | multi-hop −18.2pp; single-hop −27.3pp | ❌ |
| 2. Archives ≥ 30/1000 cold | ≥ 30 / 1000 | 142/972 (146/1000) ✅ | 27/972 (27.8/1000) | ❌ |
| 3. Latency Δ ≤ +20% | p50 ≤ 85.2s | 94s (+34%) ❌ | 86.5s (+21.9%) | ❌ |
| 4. Bench script clean exit | no crash | KeyError('threshold') ❌ | clean ✅ | ✅ |

**Overall (full): ❌ FAIL — 4 of 5 gates fail**

---

## Results — Clean subset (Q57-Q67 excluded)

70 questions: multi-hop 11, temporal 26, single-hop 33 (44 − 11 errored).

### Gate-by-gate verdict — Clean subset

| Gate | Target | v1.0a1 (failed) | v1.0a2 — subset | Pass? |
|---|---|---|---|---|
| 1. Overall Δ ≥ −2 pt (pp-scaled) | ≥ 87.6% (= 90.1 − 2.47) | 68/81 (−5) ❌ | 59/70 = 84.3% (−5.8pp) | ❌ |
| 1a. No category > 5 pp drop | each ≥ baseline − 5 pp | single-hop −9.1pp ❌ | multi-hop −18.2pp; single-hop −7.6pp | ❌ |
| 2. Archives ≥ 30/1000 cold | ≥ 30 / 1000 | 142/972 (146/1000) ✅ | 27/972 (27.8/1000) | ❌ |
| 3. Latency Δ ≤ +20% | p50 ≤ 85.2s | 94s (+34%) ❌ | 90.9s (+28.1%) | ❌ |
| 4. Bench script clean exit | no crash | KeyError('threshold') ❌ | clean ✅ | ✅ |

**Overall (subset): ❌ FAIL — 4 of 5 gates fail**

---

## Decision Distribution (from dream summary)

```
KEEP (promoted):  836
ARCHIVE:          27
MERGE:            7
PRUNE:            (not reported)
seed memories:    42
total cold:       972
```

---

## Diagnosis — what regressed vs v1.0a1 / baseline

Three categories of regression, only one of which is fixable by ignoring the outage:

### 1. multi-hop −18.2 pp (7/11 vs baseline 9/11) — REAL regression

This is the headline regression. The two new wrongs vs the v0.4 baseline:
- Q25 (multi-hop): WRONG, gold='fair, networking events, dance competition', pred='Networking events, including the last networking event, and Jon's May 2023 dance competition'
- Q30 (multi-hop): WRONG, gold='Paris, Rome', pred='Paris'

Both are *partial-credit* misses — the model identified some of the joined facts but
not all. Suggests the **Selector⇔Adder loop is dropping co-mentioned entities** when
they appear in separate memories that don't share an entity hop. The I3 MERGE-gate fix
and I4 canonical-embedding fix should have *helped* multi-hop recall, not hurt it.

Hypothesis: the v1.0a2 `min_score 0.10 → 0.15` tightening (T3) is too aggressive for
multi-hop. The borderline memories that multi-hop needs sit right at the score boundary.

### 2. single-hop −7.6 pp on clean subset (−27.3 pp full) — partly real, partly outage

On the clean subset: −7.6pp = ~2 questions wrong out of the 33 single-hops that ran.
The outage Q57-Q67 were ALL single-hop, which is why the full-run number is so much
worse.

The 2 real subset misses look like *over-specific* generator preds vs the gold short
answer ("freedom and expressing herself through dance" → "freedom"). May be a
verifier permissiveness issue, not a recall issue.

### 3. Archives 27/972 (27.8 / 1000) — fails Gate 2 by 2.2 / 1000

Off by 8% — close, but the `min_score=0.15` tightening reduced KEEPs and the gates
are conservative enough that fewer rows hit ARCHIVE. This is the **direct cost of T3**
and corroborates the multi-hop regression hypothesis above.

### 4. Latency +21.9% / +28.1% — slightly over Gate 3

Above the +20% budget. Combined with the LLM Connection errors that triggered 11×
4-attempt retries, this number is inflated by the outage; on the clean subset (where
the outage Qs are excluded but their slow retries are also excluded), latency is still
+28.1%, so this is a real cost.

---

## What changed from v1.0a1

| Fix | Commit | Expected impact | Actual impact |
|---|---|---|---|
| I4 canonical MERGE embedding | `fd55262` | +single-hop recall | unclear (single-hop subset −7.6pp) |
| Recall isolation (kind filter) | `2ee71ed` | +overall | unclear |
| `min_score` 0.10 → 0.15 | `d62aca5` | protect borderline rows | **regressed multi-hop −18.2pp** |
| I3 MERGE through gates | `bcbd84b` | +multi-hop hot members | did not help |
| C2 timeout enforcement | `936f2ee` | safety net | n/a |
| C3 on_event wiring | `569bec7` | API completeness | n/a |
| I8 FK pragma | `d4d5613` | data integrity | n/a |
| I1 token overcount | `e056762` | reporting accuracy | n/a |
| C4 dead DreamStats | `2d5000c` | code hygiene | n/a |
| Bench KeyError fix | `6932a6f` | clean exit | **PASSED Gate 4 ✅** |

---

## Decision

**❌ DO NOT PUSH v1.0a2 to origin/main.**

The v1.0a2 commit stack (12 commits ending at `90f3a52`) stays on the worktree branch
`feat/dreaming-v1` until a v1.0a3 plan addresses the regressions.

### v1.0a3 plan (high-level)

1. **Revert T3 — restore `min_score = 0.10`** (or move to 0.12 as a compromise). The
   0.15 cutoff is provably wrong for multi-hop.
2. **Audit the Selector for entity-aware co-mention preservation** — Q25 and Q30 show
   the Selector pruning a member of a multi-fact answer. May need to keep cluster
   peers when only one peer scores high.
3. **Re-bench on stable Azure** to get a clean signal. The 11-Q outage in this run was
   bad luck, not a v1.0a2 issue, but it means we can't easily isolate the multi-hop
   regression severity until rerun.
4. Investigate why the single-hop verifier is rejecting overly-detailed correct
   answers ("freedom and expressing herself through dance" → "freedom" should be
   judged correct as a containing answer).

---

_Generated 2026-05-18 13:18Z by `scripts/v1a2-gate-check.py` after bench completion._
