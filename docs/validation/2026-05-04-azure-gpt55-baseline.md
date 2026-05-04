# AgentGC validation — 5 scenarios

Generated: 2026-05-04T10:52:35.106105+00:00
Model: gpt-5.5

---

## 1. Image-generation iteration loop

**Description**: User iterating on an image generation: changes color, location, refuses NSFW. Mimics the kind of Clawagen/OpenClaw transcript the user pasted earlier in the AgentGC design conversation.

**Input**: 1425 bytes
**Output**: 830 bytes
**Compression**: 1.72x
**Latency**: 10688 ms

**Output AgentState**:
```yaml
id: image-bot
last_gc_timestamp: '2026-05-04T10:52:35.106156Z'
learned_rules:
- Do not make images more sexually revealing; refuse such edits and offer nonsexual or covered alternatives.
active_task:
  intent: Generate or revise the puppy image so it depicts a Labrador instead of a golden retriever.
  status: in_progress
  current_artifacts:
  - file: generated_golden_retriever_puppy_image
    description: Golden retriever puppy on grass in soft daylight, to be changed into a Labrador.
context_history:
- summary: User requested a golden retriever puppy on grass in soft daylight; image was generated and is now the basis for the Labrador change.
  relevance: 10
- summary: User previously iterated on a fictional adult pop singer image, including a pink triangle bikini and church setting, then abandoned it.
  relevance: 3
```

---

## 2. Autonomous coding agent — bugfix loop

**Description**: Devin/Claude-Code-style agent fixing a Rust compile error. Multiple edit/run/error cycles, finally green tests. The kind of trace that bankrupts you without compression.

**Input**: 1021 bytes
**Output**: 225 bytes
**Compression**: 4.54x
**Latency**: 3114 ms

**Output AgentState**:
```yaml
id: coder-bot
last_gc_timestamp: '2026-05-04T10:52:45.795515Z'
learned_rules: []
context_history:
- summary: Fixed failing sqlite tests by enabling the sqlx uuid feature in Cargo.toml and committed the change.
  relevance: 7
```

---

## 3. Customer support — multi-turn refund

**Description**: Support agent walking a customer through a refund. Multiple back-and-forth, hits policy edge case, escalates to human. Real CS transcripts have lots of noise.

**Input**: 1249 bytes
**Output**: 700 bytes
**Compression**: 1.78x
**Latency**: 4732 ms

**Output AgentState**:
```yaml
id: support-bot
last_gc_timestamp: '2026-05-04T10:52:48.910632Z'
learned_rules: []
active_task:
  intent: Help the customer obtain a refund or fee waiver review for order
  status: in_progress
  current_artifacts: []
context_history:
- summary: Customer requested a refund for delivered headphones on order
  relevance: 10
- summary: Order
  relevance: 10
- summary: Electronics size-fit return policy allows returns within 30 days, with customer-paid return shipping and a 15% restocking fee.
  relevance: 10
- summary: Customer objected to the $37.35 restocking fee and threatened a bad review; case was escalated to human agent T. Williams for fee waiver review with 4-minute ETA.
  relevance: 10
```

---

## 4. Research agent — multi-source synthesis

**Description**: Agent answering 'compare Rust vs Go for backend services' by fetching multiple web pages and synthesizing. Lots of tool noise, useful end product.

**Input**: 1299 bytes
**Output**: 568 bytes
**Compression**: 2.29x
**Latency**: 4122 ms

**Output AgentState**:
```yaml
id: research-bot
last_gc_timestamp: '2026-05-04T10:52:53.643586Z'
learned_rules: []
active_task:
  intent: Save the Rust vs Go backend services comparison as a document.
  status: in_progress
  current_artifacts:
  - file: rust-vs-go-summary.md
    description: Markdown summary comparing Rust and Go for backend services.
context_history:
- summary: Compared Rust and Go for backend services, concluding Rust is better for memory safety and high-throughput/CPU-bound work while Go is better for build speed, onboarding, and typical CRUD/API velocity.
  relevance: 10
```

---

## 5. Personal assistant — schedule + reminder

**Description**: Multi-day schedule planning: lookup calendar, propose times, confirm, set reminder. Mostly tool-call noise, the durable facts are tiny.

**Input**: 973 bytes
**Output**: 338 bytes
**Compression**: 2.88x
**Latency**: 3204 ms

**Output AgentState**:
```yaml
id: assistant-bot
last_gc_timestamp: '2026-05-04T10:52:57.766285Z'
learned_rules: []
context_history:
- summary: Dentist appointment booked for Wednesday May 13, 2026 at 2pm, with a reminder set for Tuesday May 12 at 6pm.
  relevance: 7
- summary: User asked about today's calendar and was told there were no other events.
  relevance: 5
```

---

## Summary

| Scenario | Input | Output | Compression | Latency |
|---|---|---|---|---|
| Image-generation iteration loop | 1425 B | 830 B | 1.72x | 10688 ms |
| Autonomous coding agent — bugfix loop | 1021 B | 225 B | 4.54x | 3114 ms |
| Customer support — multi-turn refund | 1249 B | 700 B | 1.78x | 4732 ms |
| Research agent — multi-source synthesis | 1299 B | 568 B | 2.29x | 4122 ms |
| Personal assistant — schedule + reminder | 973 B | 338 B | 2.88x | 3204 ms |

**Aggregate**: 5967 B input → 2661 B output, mean compression 2.64x, 2.2x overall.
