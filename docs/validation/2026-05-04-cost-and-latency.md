# AgentGC validation — 4 text-agent scenarios

Generated: 2026-05-04T11:27:51.618741+00:00
Model: gpt-5.5
Pricing assumption: $5/M input, $30/M output
Projection: 100 turns, consolidate every 10

---

## 1. Autonomous coding agent — bugfix loop

Devin/Claude-Code-style agent fixing a Rust compile error. Multiple edit/run/error cycles, finally green tests. The kind of trace that bankrupts you without compression.

**Per-call metrics** 
- Input: 292 tokens (≈ $0.0015)
- Output: 72 tokens (≈ $0.0022)
- Latency: 3876 ms
- Compression: 4.06× 

**Cost projection — history grows** (100 turns, prompt grows linearly)
- Without AgentGC: $7.37
- With AgentGC (consolidate every 10): $0.07
- **Savings: $7.30 (102.1× cheaper)**

**Cost projection — cache-trap** (100 turns, steady-state prompt, mutation rate 30%, cache discount 10%)
- Without AgentGC: $0.0540
- With AgentGC: $0.0495
- **Savings: $0.0045 (1.1× cheaper)**

**Output AgentState**:
```yaml
id: coder-bot
last_gc_timestamp: '2026-05-04T11:27:51.798404Z'
learned_rules: []
context_history:
- summary: 'Fixed failing SQLite tests by enabling the sqlx uuid feature in Cargo.toml and committed with message fix: enable sqlx uuid feature.'
  relevance: 7
```

---

## 2. Customer support — multi-turn refund

Support agent walking a customer through a refund. Multiple back-and-forth, hits policy edge case, escalates to human. Real CS transcripts have lots of noise.

**Per-call metrics** 
- Input: 345 tokens (≈ $0.0017)
- Output: 245 tokens (≈ $0.0073)
- Latency: 8101 ms
- Compression: 1.41× 

**Cost projection — history grows** (100 turns, prompt grows linearly)
- Without AgentGC: $8.71
- With AgentGC (consolidate every 10): $0.21
- **Savings: $8.50 (40.8× cheaper)**

**Cost projection — cache-trap** (100 turns, steady-state prompt, mutation rate 30%, cache discount 10%)
- Without AgentGC: $0.0638
- With AgentGC: $0.1361
- **Savings: $-0.0722 (0.5× cheaper)**

**Output AgentState**:
```yaml
id: support-bot
last_gc_timestamp: '2026-05-04T11:27:55.683988Z'
learned_rules:
- For electronics returns due to size or fit, standard policy is a 30-day return window, customer pays return shipping, and a 15% restocking fee.
- Escalate dissatisfied customers who dispute restocking fees to a senior agent for possible fee-waiver review.
active_task:
  intent: Help the customer obtain a refund for order 44231 after escalation over the electronics return restocking fee.
  status: in_progress
  current_artifacts: []
context_history:
- summary: Customer alice@example.com requested a refund on delivered order 44231 for 249.00 because the headphones do not fit.
  relevance: 10
- summary: Standard return offer was refund minus 37.35 restocking fee and about 8.00 return shipping, yielding a 203.65 net refund.
  relevance: 10
- summary: Customer objected to the restocking fee and threatened a bad review, so the case was escalated to senior agent T. Williams with a 4-minute ETA.
  relevance: 10
```

---

## 3. Research agent — multi-source synthesis

Agent answering 'compare Rust vs Go for backend services' by fetching multiple web pages and synthesizing. Lots of tool noise, useful end product.

**Per-call metrics** 
- Input: 367 tokens (≈ $0.0018)
- Output: 177 tokens (≈ $0.0053)
- Latency: 5367 ms
- Compression: 2.07× 

**Cost projection — history grows** (100 turns, prompt grows linearly)
- Without AgentGC: $9.27
- With AgentGC (consolidate every 10): $0.16
- **Savings: $9.11 (57.9× cheaper)**

**Cost projection — cache-trap** (100 turns, steady-state prompt, mutation rate 30%, cache discount 10%)
- Without AgentGC: $0.0679
- With AgentGC: $0.1042
- **Savings: $-0.0363 (0.7× cheaper)**

**Output AgentState**:
```yaml
id: research-bot
last_gc_timestamp: '2026-05-04T11:28:03.798443Z'
learned_rules: []
active_task:
  intent: Save the Rust versus Go backend services comparison as a document.
  status: in_progress
  current_artifacts:
  - file: rust-vs-go-summary.md
    description: Markdown document being created from the Rust versus Go backend services synthesis.
context_history:
- summary: User requested a comparison of Rust versus Go for backend services, leading to research on performance, memory safety, onboarding, build times, HTTP and gRPC support, and goroutines versus Tokio benchmarks.
  relevance: 10
- summary: Prior synthesis concluded Rust is better for high-throughput or expensive-bug services, while Go is better for team velocity and most CRUD APIs.
  relevance: 10
```

---

## 4. Personal assistant — schedule + reminder

Multi-day schedule planning: lookup calendar, propose times, confirm, set reminder. Mostly tool-call noise, the durable facts are tiny.

**Per-call metrics** 
- Input: 308 tokens (≈ $0.0015)
- Output: 103 tokens (≈ $0.0031)
- Latency: 4598 ms
- Compression: 2.99× 

**Cost projection — history grows** (100 turns, prompt grows linearly)
- Without AgentGC: $7.78
- With AgentGC (consolidate every 10): $0.10
- **Savings: $7.68 (79.5× cheaper)**

**Cost projection — cache-trap** (100 turns, steady-state prompt, mutation rate 30%, cache discount 10%)
- Without AgentGC: $0.0570
- With AgentGC: $0.0654
- **Savings: $-0.0084 (0.9× cheaper)**

**Output AgentState**:
```yaml
id: assistant-bot
last_gc_timestamp: '2026-05-04T11:28:09.176484Z'
learned_rules: []
context_history:
- summary: Scheduled a dentist appointment for Wednesday May 13, 2026 at 2:00 PM and set a reminder for Tuesday May 12 at 6:00 PM.
  relevance: 7
- summary: User asked about today's calendar and was told there were no other events.
  relevance: 5
```

---

## Summary — history-growth projection

Models the case where conversation history accumulates turn-by-turn.
Worst case for the naive approach. Best case for AgentGC.

| Scenario | In tok | Out tok | Latency | Without GC | With GC | Savings |
|---|---|---|---|---|---|---|
| Autonomous coding agent — bugfix loop | 292 | 72 | 3876 ms | $7.37 | $0.07 | **102.1×** |
| Customer support — multi-turn refund | 345 | 245 | 8101 ms | $8.71 | $0.21 | **40.8×** |
| Research agent — multi-source synthesis | 367 | 177 | 5367 ms | $9.27 | $0.16 | **57.9×** |
| Personal assistant — schedule + reminder | 308 | 103 | 4598 ms | $7.78 | $0.10 | **79.5×** |

**Aggregate (history grows): $32.58 saved, 70.1× cheaper avg over 100 turns.**

## Summary — cache-trap projection (the README's claim)

Models a steady-state prompt with prompt caching enabled at 10% cache discount,
where the agent mutates early state 30% of turns (autonomous agents typical).
AgentGC's small prompt makes cache invalidation cheap.

| Scenario | In tok | Out tok | Without GC | With GC | Savings |
|---|---|---|---|---|---|
| Autonomous coding agent — bugfix loop | 292 | 72 | $0.0540 | $0.0495 | **1.1×** |
| Customer support — multi-turn refund | 345 | 245 | $0.0638 | $0.1361 | **0.5×** |
| Research agent — multi-source synthesis | 367 | 177 | $0.0679 | $0.1042 | **0.7×** |
| Personal assistant — schedule + reminder | 308 | 103 | $0.0570 | $0.0654 | **0.9×** |

**Aggregate (cache-trap): $-0.1124 saved, 0.8× cheaper avg over 100 turns.**

