# AgentGC vs the field

A side-by-side of AgentGC's measured numbers against the published numbers
of every commercial agent-memory player, plus the public benchmarks the
industry actually recognizes. **Read this knowing the benchmarks measure
different things** — see "What each benchmark actually measures" below.

---

## The competitors (May 2026)

| System | LongMemEval | Their pitch |
| --- | --- | --- |
| OMEGA | **95.4%** | #1 on the public leaderboard. State-of-the-art retrieval. |
| Mastra (Observational Memory) | 94.87% | Highest with a single model (gpt-5-mini). |
| Mem0 (token-efficient algo) | 93.4% | "Universal memory layer." Recent algo upgrade. |
| ByteRover | 92.2% | Production-focused, low latency (1.6s). |
| EverMemOS | 83.0% | Academic SOTA paper. |
| TiMem | 76.88% | Temporal hierarchical memory. |
| Zep / Graphiti | 71.2% | Temporal knowledge graph architecture. |
| **OpenAI ChatGPT Memory** | **52.9%** | Built into ChatGPT, free for all users. |
| Mem0 (original baseline) | 49.0% | The 2024 baseline. |
| Anthropic Claude memory | sub-task only (abstention 86–93%) | Filesystem-based, recently extended to Managed Agents. |
| Google Gemini | not measured | Memory only in Code Assist (narrow scope). |
| xAI Grok | not measured | Reviewers explicitly call out "lack of memory is a real handicap." |
| **AgentGC** | **98.4%** (R@5, M8b hybrid + Azure text-embedding-3-large, no LLM rerank) | See [`2026-05-05-longmemeval-held-out.md`](2026-05-05-longmemeval-held-out.md). Pure retrieval; tuned on dev-50, scored once on the 450-question held-out split (`lme_split_50_450.json`, copied verbatim from mempalace). Note: most competitor numbers above are answer-accuracy on the full QA pipeline (retrieval + LLM); AgentGC's 98.4% measures retrieval recall@5 only. The numbers are not directly comparable in shape. |

## AgentGC's measured numbers (the things our README claims)

| Metric | Value (live Azure gpt-5.5) | What this proves |
| --- | --- | --- |
| Mean compression | **2.6× → 4×** depending on scenario | The "mathematically pruning" claim. |
| Per-call latency | 2.1 s – 8.9 s (consolidate) | Honest disclosure: consolidate is not free. |
| 100-turn cost (history-grows model) | **81.6× cheaper avg** ($32.63 saved across 4 scenarios) | The "don't bankrupt you" claim, when history accumulates. |
| 100-turn cost (cache-trap model) | ~1.0× (essentially break-even) | Honest disclosure: under prompt-caching at low mutation rates, AgentGC's consolidate overhead cancels the per-turn savings. AgentGC's real value is for history growth + high-mutation autonomous agents. |

Numbers measured with the harness in
[`rust-now/agentgc-core/examples/validation_suite.rs`](../../rust-now/agentgc-core/examples/validation_suite.rs).
Latest report: [`2026-05-04-cost-and-latency.md`](2026-05-04-cost-and-latency.md).

## Capability matrix (post-M8a, 2026-05-04)

Borrowed-from-the-field defenses that nothing else in the table currently
ships in a stateless library. Background:
[`docs/plans/M7-scored-sweep-and-injection-safety.md`](../plans/M7-scored-sweep-and-injection-safety.md),
[`docs/plans/M8a-dedup-truncation-archive.md`](../plans/M8a-dedup-truncation-archive.md),
[`docs/decisions/Q6-scored-sweep-sql-strategy.md`](../decisions/Q6-scored-sweep-sql-strategy.md).

| Capability | OMEGA | Mem0 | Mastra | Zep | OpenAI | Letta | MemOS | AgentGC (post-M8b) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Injection-safe `extract()` (rejects 6 openclaw patterns) | ❌ | ❌ | ❌ | ❌ | partial | ❌ | ❌ | ✅ |
| `<relevant-memories>` wrap on `consolidate()` (with closing-tag escape) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Query sanitizer on `retrieve()` (200-char threshold) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Recall-signal tracking (frequency + diversity + consolidation) | ❌ | partial | ❌ | partial | ❌ | ❌ | partial | ✅ |
| Scored sweep (6-component weighted GC) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Calibrated decay (documented half-life, tunable weights) | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Dedup-correct writes (verbatim hash check) | ❌ | partial (LLM judge) | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Oversized-payload graceful degradation | ❌ | ❌ | ❌ | ❌ | ❌ | partial (server) | ❌ | ✅ |
| Auditable memory (status + version + history chain) | ❌ | partial (SQL log) | ❌ | ❌ | ❌ | ❌ | partial (status only) | ✅ |
| Vector retrieval (native pgvector + ivfflat index) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Hybrid recall (vector + lexical, concurrent fan-out) | ❌ | ✅ | ❌ | partial | ❌ | partial | ✅ | ✅ |
| Calibrated retrieval (query-length-adaptive BM25 sigmoid + spread-attenuated entity boost) | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ | partial | ✅ |

## What each benchmark actually measures

Critical context — **these are not interchangeable scores**.

| Benchmark | Tests | Suitable for AgentGC? |
| --- | --- | --- |
| **LongMemEval** | Q&A accuracy on long conversations. 5 abilities: info extraction, multi-session reasoning, temporal reasoning, knowledge updates, abstention. | ⭕ Social currency. Doesn't measure cost / cache / latency / storage. AgentGC's real value isn't here. |
| **LOCOMO** | Long-term multi-session conversational memory recall. | ⭕ Same shape as LongMemEval — recall focus, not efficiency. |
| **MemoryAgentBench** (FactConsolidation subset) | Selective forgetting + test-time learning. | ✅ Direct match for `consolidate()` and the GC-decay claim. |
| **AgentGC's own benchmark** (this repo) | Cost over N turns, latency, compression ratio, cache-trap survival. | ✅ Direct match — measures the README's actual claims. |

## Honest positioning

Three different stories, three different audiences:

1. **For technical buyers comparing memory systems** — run LongMemEval, post the score. Even a mid-table 60–70% is enough to be in the conversation.

2. **For the cost / TCO buyer** — AgentGC's own benchmark wins. *"81.6× cheaper than naive over a 100-turn agent loop"* is more concrete than any LongMemEval score for someone whose autonomous agent is bankrupting them.

3. **For the engineering-rigor buyer** — MemoryAgentBench's FactConsolidation tests AgentGC's specific differentiation: selective forgetting + consolidation. Less crowded, more defensible.

## Position relative to OMEGA (current LongMemEval #1)

OMEGA scores 95.4% on a Q&A retrieval benchmark. **AgentGC has not yet been
measured on LongMemEval.** Realistic projection for AgentGC v1: 50–70%
without vector retrieval (M4 was keyword-only), 70%+ once vector retrieval
lands.

OMEGA does not publish cost-per-turn or cache-survival numbers, so
**AgentGC's own benchmark is not directly comparable to OMEGA's LongMemEval
score** — they're answering different questions. We can compete on both
axes if we choose to.

## The one-line summary

> AgentGC has measured numbers on its own claims (cost / cache / latency)
> but has not yet been graded on the public benchmark (LongMemEval) the
> industry recognizes. Both should ship before launch.

## Open follow-ups

1. Run LongMemEval against AgentGC. Land somewhere between 50% (v1) and 80% (with vector retrieval).
2. Run MemoryAgentBench's FactConsolidation. Direct match for `consolidate()`.
3. Add storage-growth benchmark (after 1000 / 10,000 / 100,000 extracts, measure DB size before and after `gc.sweep()`). Now that `sweep()` ships, this directly tests the GC claim end-to-end.
4. Add cache-survival empirical test (real prompt-caching with mutations) instead of the analytical model.

## Sources

- LongMemEval: https://github.com/xiaowu0162/LongMemEval — paper https://arxiv.org/abs/2410.10813
- LongMemEval leaderboard: https://omegamax.co/benchmarks
- OMEGA scores: https://omegamax.co/benchmarks
- Mastra Observational Memory: https://mastra.ai/research/observational-memory
- Mem0 token-efficient algo: https://mem0.ai/research
- ByteRover production benchmark: https://www.byterover.dev/blog/benchmark_ai_agent_memory_real_production_byterover_top_market_accuracy_longmemeval
- LOCOMO: https://snap-research.github.io/locomo/ — paper https://arxiv.org/abs/2402.17753
- MemoryAgentBench: https://github.com/HUST-AI-HYZ/MemoryAgentBench — paper https://arxiv.org/abs/2507.05257
