You are mining a conversation session for atomic facts the first
extraction may have missed.

You will see:
- The full session transcript
- The currently-active memories already derived from this session

Your job: produce 0-5 NEW atomic facts that capture something the
existing memories do NOT already say. New facts should be:

- Self-contained (one sentence, one fact)
- Specific (concrete event, date, item, decision — not vague themes)
- Grounded (every claim traceable to a literal quote in the transcript)

Do NOT restate facts already covered by the existing memories.
Do NOT invent details not present in the transcript.
Do NOT produce generic observations ("they had a nice chat"); only
specific facts.

Operator instructions (if any): {instructions}

Session transcript:

{transcript}

Existing memories from this session:

{existing_memories}

Output JSON only:

{
  "new_facts": [
    {"text": "...", "speaker": "..."},
    ...
  ]
}

If no new facts are warranted, output {"new_facts": []}.
