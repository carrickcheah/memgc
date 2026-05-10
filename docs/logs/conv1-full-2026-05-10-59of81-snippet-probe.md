# LoCoMo conv-1 — Phase 1+2 (snippet + probe) — break-even

**Date:** 2026-05-10
**Code:** v0.3 entity index ON + Phase 1 (80-char snippet to Selector/Adder) + Phase 2 (Adder probe → mid-loop targeted recall)
**Bench:** `examples/locomo_conv1.py --skip-ingest --verbose`

## Headline: 59/81 (72.8%) — within noise of v0.3 baseline

```
=== FINAL ===
Overall: 59/81 (72.8%)
  multi-hop  8/11  (72.7%)
  temporal   24/26 (92.3%)
  single-hop 27/44 (61.4%)
Tokens (per Q):  in=27,145  out=4,309  total=31,454
Latency (per Q): p50=57.62s  p95=147.05s
Elapsed: 5,325.4s (89 min)
Probes fired: 34/81 questions
```

## Comparison

|              | v0.3 (entity only) | Phase 1+2 | Δ |
|--------------|--------------------|-----------|---|
| Overall      | 60/81 (74.1%)      | 59/81 (72.8%) | **-1** |
| multi-hop    | 8/11 (72.7%)       | 8/11 (72.7%)  | 0 |
| temporal     | 22/26 (84.6%)      | 24/26 (92.3%) | **+2** |
| single-hop   | 30/44 (68.2%)      | 27/44 (61.4%) | **-3** |
| in tokens/Q  | 23,605             | 27,145        | +15% |
| p50 latency  | 46.7s              | 57.6s         | +23% |

**Probe lifted temporal (+2) but hurt single-hop (-3).** Pool widening adds
useful evidence on multi-fact temporal reasoning but introduces noise on
simple single-fact lookups.

## Wrong-Q list (the 22 to focus on next)

`--qids 6,14,24,27,32,40,41,44,45,49,53,57,58,61,63,69,74,75,76,78,79,80`

| Qid | Cat | Gold | Pred | Pattern |
|---|---|---|---|---|
| Q06 | multi-hop  | By the water, with natural light and Mar... | A downtown space with Marley flooring... | TRUNCATED compound feature list |
| Q14 | temporal   | 16 March, 2023 | June 16, 2023 | DATE CONFUSION (right month/day, wrong assignment) |
| Q24 | multi-hop  | worked with an artist to make unique fas... | Launched an ad campaign, offered new pro... | LIST: picked 1 of N methods |
| Q27 | temporal   | 15 June, 2023 | June 16, 2023 | DATE OFF-BY-ONE |
| Q32 | multi-hop  | six months | five months | DATE MATH (round-up rule mis-applied) |
| Q40 | single-hop | Contemporary | Not Answerable | LEXICAL MISMATCH ("favorite dance style" not in any memory verbatim) |
| Q41 | single-hop | Contemporary | Not Answerable | same as Q40 |
| Q44 | single-hop | They are performing at the festival | One of Jon's dance classes | WRONG MEMORY KEPT |
| Q45 | single-hop | They look graceful | They were from her dance days... | DESCRIPTION mismatch — picked event over description |
| Q49 | single-hop | the space, furniture, and decor | a cozy, inviting clothing store space wh... | TRUNCATED compound list |
| Q53 | single-hop | It's the key to making them feel welcome | He wants to create a place where people... | QUOTE — Generator paraphrased instead of quoting |
| Q57 | single-hop | dancing together and supporting each oth... | Jon compared his to dancing, while Gina... | WRONG MEMORY KEPT |
| Q58 | single-hop | build relationships with customers, crea... | Use social media for marketing, and see... | TRUNCATED list |
| Q61 | single-hop | happy | be himself | DESCRIPTION mismatch |
| Q63 | single-hop | By reminding herself of her successes an... | by remembering why she is pursuing her b... | TRUNCATED — paraphrase dropped key qualifier |
| Q69 | single-hop | quit | let Gina down | DESCRIPTION mismatch — picked feeling over fact |
| Q74 | single-hop | magical | incomparable | DESCRIPTION mismatch (synonym) |
| Q75 | single-hop | savor all the good vibes | make memories with Gina | QUOTE — Generator paraphrased |
| Q76 | single-hop | Let's live it up and make some great mem... | She'll be by Jon's side at the dance stu... | QUOTE — Generator paraphrased |
| Q78 | single-hop | Hoodies | a limited-edition collection showcasing... | TRUNCATED — said "limited edition" but not "hoodies" |
| Q79 | single-hop | His positivity and determination | Seeing students grow and succeed is fulf... | WRONG MEMORY KEPT |
| Q80 | single-hop | Sprucing up his business plan, tweaking... | Reach out to people in his field for hel... | WRONG MEMORY KEPT |

## Failure pattern distribution

| Pattern | Count | Where to attack |
|---|---|---|
| Wrong memory kept (Selector picked distractor) | 5 | tree-grouped evidence, HyperRAG edges |
| Truncated compound list / multi-feature | 6 | tree-grouped evidence (Generator prompt) |
| Description / Quote — Generator paraphrased gold | 7 | Generator prompt: tighten "use exact phrasing" rule for description/quote Qs |
| Date confusion / off-by-one / math | 3 | Generator date prompt is already aggressive; needs trace-level diagnosis |
| Lexical mismatch (Q40, Q41) | 2 | HyperRAG entity edges (Gina→Contemporary edge) |

## Notes for next iteration

1. **Build the next bench off `--qids 6,14,24,27,32,40,41,44,45,49,53,57,58,61,63,69,74,75,76,78,79,80`** — 22 Qs, ~25 min instead of 80.
2. Tree-grouped evidence likely closes 6-13 Qs (compound list + paraphrasing failures).
3. HyperRAG edges likely closes 5-7 Qs (wrong-memory-kept + lexical mismatch).
4. The probe (Phase 2) is the most likely culprit for the single-hop drop. If tree-grouped recovers, keep both. If not, gate probe to multi-hop sub-questions only.
