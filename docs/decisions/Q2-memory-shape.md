# Q2 — Memory shape: one type or two?

**Status:** ✅ Locked 2026-05-04
**Context:** PLAN.md → Open Questions → Q2

---

## The question, in plain English

When AgentGC saves things to your database, what does it actually save?

- **One big snapshot** containing everything the agent currently knows — and rewrite it whenever something changes?
- **Many small fact-rows** — and *generate* a clean snapshot on demand from those rows?

---

## What OpenClaw does (and why it's relevant)

[OpenClaw](https://docs.openclaw.ai) is an agent memory system that's been in production at scale. We're not copying it, but we should learn from it. Their model is the strongest evidence for the two-type approach.

### OpenClaw uses *three* tiers of memory:

| File | What it holds | Lifetime |
| --- | --- | --- |
| `memory/YYYY-MM-DD.md` | Daily notes — atomic observations, time-keyed | Short-term |
| `MEMORY.md` | Long-term durable facts, preferences, decisions | Promoted only after passing thresholds |
| Generated snapshot | What gets loaded into the agent's context each session | Computed fresh, never stored |

### Two principles we should steal directly:

**Principle 1 — Storage and snapshot are different things.**
> *"The model only remembers what gets saved to disk."*

OpenClaw never confuses *what is durable* (files on disk) with *what the agent reads* (a curated view loaded at session start). They're built from each other but they are not the same artifact.

**Principle 2 — Promotion is selective.**
Not everything the agent observes becomes durable memory. OpenClaw runs a "dreaming" pass that scores observations on recall frequency and query diversity, then only promotes the high-signal items into `MEMORY.md`. This keeps long-term memory from drowning in noise.

---

## Applying this to AgentGC

### Two types now, room for three later

For our prototype + first production cut, two types is the right scope:

| AgentGC type | OpenClaw equivalent | What it does |
| --- | --- | --- |
| **`Memory`** (one row per fact) | Daily notes | Stored permanently. Written by `extract()`. Queried by `retrieve()`. |
| **`AgentState`** (YAML snapshot) | Generated session view | Built fresh by `consolidate()`. Never stored. Handed to the LLM. |

Future expansion (add when needed, not now):
- A **`PromotedMemory`** layer between the two, equivalent to OpenClaw's `MEMORY.md` — only memories that survive a threshold (recall count, age, importance) get promoted. Lets `consolidate()` ignore noise. We can add this in M5+ once we have real usage data showing what should get promoted.

### Why this shape, in plain language

Think of it as a **doctor's office filing system**:

- `Memory` rows are **index cards** — each card is one fact about the patient. *"Allergic to penicillin."* *"Mother had diabetes."* Cards stay in the folder forever (until explicitly thrown away).
- `AgentState` is the **one-page briefing** the doctor writes before each visit — built from the cards, never saved as a file. Next visit, write a fresh briefing from the current cards.

### Why not "one big snapshot"?

| Operation | One big snapshot | Cards + briefing |
| --- | --- | --- |
| Add one fact | Read whole snapshot, rewrite whole file | Append one row |
| Search ("what is the patient allergic to?") | Parse whole snapshot every time | Query one column |
| Throw away outdated info | Edit the snapshot carefully without breaking it | Drop one row |
| Hand a clean view to the LLM | The snapshot *is* the view (always potentially stale) | Generate fresh on demand |

Five hundred reasoning steps per autonomous task means option-1 has us rewriting the snapshot 500 times for one job. Option-2 writes 500 small rows and computes the snapshot once at the end. The math isn't close.

### One honest caveat

LLM compression isn't perfectly deterministic — same rows in, slightly different snapshots out. This is fine in practice (LLMs always vary slightly). If it ever matters, we can cache snapshots later. Not for v1.

---

## Decision

**Two types: `Memory` (atomic, stored) + `AgentState` (snapshot, generated).**

Reserve the option to add a `PromotedMemory` tier later if real usage shows that `consolidate()` is drowning in low-signal rows — that would be borrowing OpenClaw's full three-tier promotion model.

---

## What this changes in the build plan

- **M1** (YAML schema) defines `AgentState` only — the snapshot shape.
- **M2** (storage) stores `Memory` rows. `AgentState` is *not* a stored entity.
- **M3** (`consolidate`) reads `Memory` rows, asks the LLM to compress them into an `AgentState`, returns the snapshot, **does not save the snapshot**.
- **M4** (`extract`, `retrieve`) operates on `Memory` rows directly.

---

## References

- OpenClaw memory overview: https://docs.openclaw.ai (the doc you pasted)
- OpenClaw repo (local): `/Users/carrickcheah/Project/root_ai/openclaw/extensions/memory-core/`
- AgentGC build plan: [`PLAN.md`](../../PLAN.md) → "Open questions" → Q2
