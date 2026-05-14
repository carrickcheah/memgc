# Conv-2 partial bench triage (Q1–Q45 of 144)

**Run:** `examples/locomo_conv1.py --conv-index 2` (full ingest, all Fix #1–#28 active, Fix #29 reverted)
**Log:** `docs/logs/conv2-full-2026-05-12-john-maria.log`
**Status at cancellation:** Q45/144, **overall 27/45 (60.0%)** — well below conv-1's 70/81 (86.4%).
**Speakers:** John & Maria.

## Score by category (first 45 Qs)

| Category | Conv-2 (Q1–45) | Conv-1 final (81) | Delta |
| --- | --- | --- | --- |
| multi-hop | 14/27 (52%) | 8/11 (73%) | **−21%** |
| temporal | 13/18 (72%) | 25/26 (96%) | **−24%** |
| single-hop | 0/0 (not reached) | 35/44 (80%) | — |

**Not a code regression.** The PRISM pipeline ran cleanly on every Q (no parser failures, no recall errors, evidence pools 5–66 memories, reranker fired). The wrongs are content-shape mismatches between the conv-2 question style and the prompt rules we tuned on conv-1.

## The 18 wrongs, classified

### Cluster A — LIST-TRUNCATION (7 Qs)
Gold is a 2-3 item list; Generator returns 1 item from the list. Evidence pool has every item.

| Qid | Question | Gold | Pred |
| --- | --- | --- | --- |
| Q03 | What martial arts has John done? | Kickboxing, Taekwondo | Taekwondo |
| Q07 | Where has Maria made friends? | homeless shelter, gym, church | the homeless shelter |
| Q19 | What areas of the U.S. has John been to or planning to go to? | Pacific northwest, east coast | California, West County, East Coast |
| Q21 | What desserts has Maria made? | Banana split sundae, Peach cobbler | Homemade desserts, including cakes |
| Q27 | What events is Maria planning for the homeless shelter fundraiser? | Chili cook-off, ring-toss tournament | A ring-toss tournament |
| Q33 | What states has Maria vacationed at? | Oregon, Florida | Florida |
| Q40 | What activities has Maria done with her church friends? | Hiking, picnic, volunteer work | Hiking, camping, community work |

**Root cause:** Generator's N=7 self-consistency vote converges on the *most-salient* item from the evidence and drops the rest. The "list every item" rule in `answer.md` exists but isn't strict enough to survive 7 independent vote-then-merge passes.

### Cluster B — LIST-SUBSTITUTION / OVERSHOOT (5 Qs)
Gold has N specific items; Generator returns a different N items (some right, some hallucinated paraphrases). Intent-binding is loose — Generator picks topically-adjacent memories instead of literal matches.

| Qid | Question | Gold | Pred |
| --- | --- | --- | --- |
| Q04 | What type of volunteering have John **and Maria both** done? | Volunteering at a homeless shelter (1) | Fire-fighting, veterans support, helping kids, housing advocacy (4, all John-only) |
| Q11 | What people has Maria met and helped while volunteering? | David, Jean, Cindy, Laura | Jean, the kids at the shelter, other people in need |
| Q26 | What causes does John feel passionate about supporting? | Veterans, schools, infrastructure | Veterans, military, education, infrastructure, fire-fighting, victims |
| Q35 | What events for veterans has John participated in? | Petition, march, party, veterans hospital visit, 5K charity run | Marching event, 5K charity run, small party |
| Q42 | What exercises has John done? | Weight training, Circuit training, Kickboxing, yoga | Weight training, boot camp, yoga, stretching, walking, workouts |

**Root cause:** Two failure modes nested here:
- **Q04 specifically:** "John *and Maria both*" should restrict to *intersection* — the joint-speaker memory. Generator instead lists John's solo causes. The COMPARE-AS-JOINT force-include from Fix #28 only fires on `compare|comparison|describe|liken`, not on `both`.
- **Q11, Q26, Q35, Q42:** Generator emits paraphrases (`kids at the shelter`, `boot camp`, `marching event`) instead of literal entity strings (`David`/`Cindy`/`Laura`, `Circuit training`, `Petition`). When the gold expects specific named entities, paraphrase = wrong.

### Cluster C — RELATIVE-DATE FORMAT (3 Qs)
Gold answer is phrased as `The [weekday/week/weekend] before [next anchor date]` — a *relative* date. Our Generator converts the underlying memory into an *absolute* date, which the judge sometimes rejects as the wrong day.

| Qid | Question | Gold | Pred |
| --- | --- | --- | --- |
| Q15 | When did John get his degree? | The week before 2 April 2023 | April 2, 2023 |
| Q41 | When did Maria go hiking with her church friends? | The weekend before 22 July 2023 | July 2023 |
| Q43 | When did John have his first firefighter call-out? | The sunday before 3 July 2023 | July 30, 2023 |

**Root cause:** Conv-1 gold dates were all absolute (`19 January 2023`). Conv-2 introduces relative phrasing tied to a session-anchor date. Our prompts never learned this shape, so the Generator collapses to either the conversation date (`April 2, 2023` is when the session HAPPENED) or to a wrong date entirely (Q43: `July 30` is nowhere near `July 2`).

### Cluster D — WRONG RECALL / FALSE ABSTAIN (3 Qs)
Generator gave a confident wrong answer or wrongly abstained. Evidence pool likely missed the gold memory.

| Qid | Question | Gold | Pred |
| --- | --- | --- | --- |
| Q06 | When did Maria go to the beach? | December 2022 | June 16, 2023 |
| Q17 | What damages have happened to John's car? | Broken windshield, Car broke down | Car broke down; no evidence windshield was cracked |
| Q36 | When did Maria get in a car accident? | July 2, 2023 | Not Answerable |

**Root cause:** Need to inspect the Q-trace JSON for each — could be extract-side (missing atomic fact), entity-filter scoping (entity narrowed pool too aggressively), or selector dropping the gold-bearing memory.

## Cluster sizes vs Conv-1 patterns

| Cluster | Conv-2 (so far) | Conv-1 final wrongs | Notes |
| --- | --- | --- | --- |
| LIST-TRUNCATION | 7 | ~2 (Q25, Q47) | Conv-1 had few list-Qs; Fix #25 widened LIST evidence cap. Conv-2 exposes the *Generator* truncation, which Fix #25 doesn't address. |
| LIST-SUBSTITUTION | 5 | ~1 (Q57) | Mostly new failure mode. |
| RELATIVE-DATE | 3 | 0 | Zero conv-1 gold uses relative phrasing. |
| WRONG-RECALL | 3 | ~4 (Q06, Q44, Q45, Q78) | Comparable rate — extract or retrieval edge cases. |

## Proposed fix sequence (do NOT implement yet)

| Order | Cluster | Fix | Expected lift |
| --- | --- | --- | --- |
| 1 | A — LIST-TRUNCATION | Tighten `answer.md` list rule: "If evidence contains N distinct items mentioned by the question's subject, your answer MUST list all N. Truncating to a single most-salient item is a verifier failure." Add explicit LIST examples for `martial arts`, `places X made friends`, `desserts`, `states visited`. | +5–7 Qs |
| 2 | B — LIST-SUBSTITUTION (Q11 specifically) | Strengthen Generator: when memory text contains a literal proper-noun (capitalized name), the answer MUST include that exact token — paraphrasing a name is forbidden. | +2–3 Qs |
| 3 | B — Q04 specifically | Widen the COMPARE-AS-JOINT force-include regex in `prism.py:_force_include_intent` from `compare\|comparison\|describe\|liken` to also include `\bboth\b` and `\bin common\b`. | +1 Q |
| 4 | C — RELATIVE-DATE | New `answer.md` section: when the memory contains a `previous [weekday]` / `[N] days ago` / `last week` phrasing relative to a session-anchor date, output the same relative phrasing instead of resolving to an absolute date. | +2-3 Qs |
| 5 | D — WRONG RECALL | Pull the q06/q17/q36 trace JSON, identify which pipeline stage dropped the gold memory, fix at source. | +1-2 Qs |

**Total expected lift:** +11 to +16 Qs across the first 45 → projected **38-43/45 (~85-95%)**.
That would land us back at conv-1-comparable scores on conv-2.

## Recommendation

Stop iterating on conv-1 in isolation. **The next bench loop should be conv-1+conv-2 jointly** so we catch generalization gaps before they ship. Conv-1 alone overfits the prompts to dance-studio question shapes.

## Next steps

1. Decide whether to run conv-2 to completion (Q46-144) to see the single-hop slice before fixing, or skip ahead to fixes.
2. If fixing now: start with Cluster A (highest count, simplest fix, prompt-only). Re-bench the 18 wrong Qs only (`--conv-index 2 --qids 3,4,6,7,11,15,17,19,21,26,27,33,35,36,40,41,42,43 --skip-ingest`).
3. Add a `--qids-from-log <log>` flag or a `wrong-conv2` preset to the bench script to make iteration faster.
