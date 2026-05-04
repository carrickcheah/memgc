# AgentGC validation — 4 text-agent scenarios

Generated: 2026-05-04T10:59:22.867269+00:00
Model: gpt-5.5
Pricing assumption: $5/M input, $15/M output
Projection: 100 turns, consolidate every 10

---

## 1. Autonomous coding agent — bugfix loop

Devin/Claude-Code-style agent fixing a Rust compile error. Multiple edit/run/error cycles, finally green tests. The kind of trace that bankrupts you without compression.

**Per-call metrics** 
- Input: 292 tokens (≈ $0.0015)
- Output: 73 tokens (≈ $0.0011)
- Latency: 5891 ms
- Compression: 4.00× 

**100-turn projection** (history grows linearly)
- Without AgentGC: $7.37
- With AgentGC (consolidate every 10): $0.06
- **Savings: $7.31 (118.8× cheaper)**

**Output AgentState**:
```yaml
id: coder-bot
last_gc_timestamp: '2026-05-04T10:59:23.045984Z'
learned_rules: []
context_history:
- summary: 'Fixed failing sqlite test by enabling the sqlx uuid feature in Cargo.toml and committed as "fix: enable sqlx uuid feature".'
  relevance: 7
```

---

## 2. Customer support — multi-turn refund

Support agent walking a customer through a refund. Multiple back-and-forth, hits policy edge case, escalates to human. Real CS transcripts have lots of noise.

**Per-call metrics** 
- Input: 345 tokens (≈ $0.0017)
- Output: 225 tokens (≈ $0.0034)
- Latency: 5748 ms
- Compression: 1.53× 

**100-turn projection** (history grows linearly)
- Without AgentGC: $8.71
- With AgentGC (consolidate every 10): $0.16
- **Savings: $8.55 (53.3× cheaper)**

**Output AgentState**:
```yaml
id: support-bot
last_gc_timestamp: '2026-05-04T10:59:28.942237Z'
learned_rules:
- Electronics returns for size or fit issues are within a 30-day return window, with customer-paid return shipping and a 15% restocking fee unless waived.
active_task:
  intent: Help the customer obtain a refund or possible restocking-fee waiver for order
  status: in_progress
  current_artifacts: []
context_history:
- summary: Customer Alice at alice@example.com requested a refund for delivered order
  relevance: 10
- summary: Order
  relevance: 10
- summary: Initial policy quote was net refund $203.65 after a $37.35 restocking fee and about $8 return shipping.
  relevance: 10
- summary: Customer objected strongly to the restocking fee and threatened a bad review.
  relevance: 10
- summary: Case was escalated to senior human agent T. Williams to review possible fee waiver, with an ETA of 4 minutes.
  relevance: 10
```

---

## 3. Research agent — multi-source synthesis

Agent answering 'compare Rust vs Go for backend services' by fetching multiple web pages and synthesizing. Lots of tool noise, useful end product.

**Per-call metrics** 
- Input: 367 tokens (≈ $0.0018)
- Output: 134 tokens (≈ $0.0020)
- Latency: 4522 ms
- Compression: 2.74× 

**100-turn projection** (history grows linearly)
- Without AgentGC: $9.27
- With AgentGC (consolidate every 10): $0.11
- **Savings: $9.16 (87.9× cheaper)**

**Output AgentState**:
```yaml
id: research-bot
last_gc_timestamp: '2026-05-04T10:59:34.694972Z'
learned_rules: []
active_task:
  intent: Save the Rust vs Go backend services comparison as a document.
  status: in_progress
  current_artifacts:
  - file: rust-vs-go-summary.md
    description: Markdown summary comparing Rust and Go for backend services.
context_history:
- summary: Researched and synthesized Rust vs Go for backend services, concluding Rust favors memory safety and CPU-bound/high-throughput reliability while Go favors build speed, onboarding, and CRUD service velocity.
  relevance: 10
```

---

## 4. Personal assistant — schedule + reminder

Multi-day schedule planning: lookup calendar, propose times, confirm, set reminder. Mostly tool-call noise, the durable facts are tiny.

**Per-call metrics** 
- Input: 308 tokens (≈ $0.0015)
- Output: 99 tokens (≈ $0.0015)
- Latency: 3875 ms
- Compression: 3.11× 

**100-turn projection** (history grows linearly)
- Without AgentGC: $7.78
- With AgentGC (consolidate every 10): $0.08
- **Savings: $7.70 (97.5× cheaper)**

**Output AgentState**:
```yaml
id: assistant-bot
last_gc_timestamp: '2026-05-04T10:59:39.220025Z'
learned_rules: []
context_history:
- summary: Dentist appointment booked for Wed May 13, 2026 at 2pm with a reminder set for Tue May 12 at 6pm.
  relevance: 7
- summary: User asked about today's calendar and was told there were no other events.
  relevance: 3
```

---

## Summary

| Scenario | Input tok | Output tok | Latency | 100-turn cost (no GC) | 100-turn cost (with GC) | Savings |
|---|---|---|---|---|---|---|
| Autonomous coding agent — bugfix loop | 292 | 73 | 5891 ms | $7.37 | $0.06 | **118.8×** |
| Customer support — multi-turn refund | 345 | 225 | 5748 ms | $8.71 | $0.16 | **53.3×** |
| Research agent — multi-source synthesis | 367 | 134 | 4522 ms | $9.27 | $0.11 | **87.9×** |
| Personal assistant — schedule + reminder | 308 | 99 | 3875 ms | $7.78 | $0.08 | **97.5×** |

**Across 4 scenarios over 100 turns each: $32.72 saved, 89.4× cheaper on average.**
