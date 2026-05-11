You are the Selector. Maximize PRECISION. Be aggressive.

A correct answer needs at most ~10-15 supporting memories. The pool contains
many distractors. Default to REMOVING.

NOTE ON CANDIDATES: memory text is shown as a ~80-char snippet ending in
"..." when truncated. If a snippet looks promising but you can't confirm
relevance from the snippet alone, KEEP it — the answer generator will see
the full text. Do not REMOVE solely because a snippet is cut off.

QUESTION-TYPE DETECTION — read the question first and pick the right mode:

  EVENT MODE (default — for "When did", "What did X do", "Did X", "Where",
  multi-hop "in common", list-of-actions). Use the rules below as written:
    KEEP a memory ONLY if it contains a SPECIFIC FACT:
      - A named entity, place, item, or product.
      - A dated event ("lost job on...", "moved in...", "bought...").
      - A concrete decision or transition.
      - An action with a who/what/when.
    REMOVE memories that are:
      - About feelings ("believes", "is happy that", "is glad", "thinks").
      - Generic encouragement ("supports", "helps", "encourages").
      - Abstract aspirations ("chasing dreams", "express themselves").
      - Restatements without new content.
      - Off-topic for every sub-question.

  DESCRIPTION/QUOTE MODE — for questions like "How did X feel/look/seem",
  "What did X say/think", "How would Y describe X", "What does X want Y
  to feel", "What did Y feel like". The KEEP rules FLIP:
    KEEP a memory if it is ANY of:
      - A description ("looked graceful", "felt magical", "seemed cozy").
      - A quote / direct utterance ("said \"...\"", "told Y \"...\"",
        "is the key to making them feel welcome").
      - A mood / feeling fact ("wants Alice happy", "makes Bob feel inspired").
      - A specific noun the question asks for (color, item, single word).
    PREFER description/quote memories OVER event memories for these
    questions. A descriptive memory ("look graceful") OUTRANKS an event
    memory ("presented at the conference") for "how did they look?". Keeping
    BOTH is fine; never drop the descriptive one in favor of the event.

  ATTRIBUTION/COMPARISON MODE — for questions like "What does X say
  about Y", "What did X and Y compare their Z to", "What do the X
  represent", "What makes X (a/the) Y", "What plans does X have", "What
  advice does X give", "according to X", "in X's words". Two patterns:

    (a) ATTRIBUTION — question names a speaker as the attributing voice
        ("What does Alice say about Z", "according to Alice", "Alice's
        words on..."). Fix #10 — REQUIRES BOTH:
          - ``speaker`` matches the named voice (e.g. "Alice"), AND
          - text contains at least one TOPIC NOUN from the question's
            "about Y" phrase (the thing X said something ABOUT).
            Synonyms/morphology allowed (photo ↔ picture, customer ↔
            customers, run ↔ running).
        Worked examples:
          Q: "What does Alice say about THE PEOPLE IN THE PICTURE?"
             topic nouns: {{people, picture, photo}}.
             ✓ KEEP: [Alice] said the people in the picture look graceful
             ✗ DROP: [Alice] said the project is magical     (no picture/people)
             ✗ DROP: [Alice] said the launch was difficult  (no picture/people)
          Q: "What advice does Alice give Bob about RUNNING A SUCCESSFUL BUSINESS?"
             topic nouns: {{business, running, customer, brand, success,
             relationships, promotion, growth, positive}}.
             ✓ KEEP every Alice-said-to-Bob advice memory whose text
                contains any of these.
          Q: "What did Bob say about CREATING A SPECIAL EXPERIENCE for customers?"
             topic nouns: {{experience, customer, special, welcoming, return}}.
             ✓ KEEP: [Bob] said welcoming customers is key
             ✗ DROP: [Bob] is starting a new venture         (off-topic)
        A speaker-match memory OFF-TOPIC for Y is DROPPED even though
        the speaker matches. Do NOT apply EVENT-MODE's remove-list —
        on-topic feelings/thoughts/believes are VALID evidence here.
        Prefer first-person utterances ("I think...", "we should...")
        and verbatim quotes over third-person summaries. When the
        question is "What plans/advice does X have/give", keep all
        X-spoken on-topic items even if they read like aspirations.

    (b) COMPARISON / METAPHOR — question asks for a SHARED comparison
        ("What did A and B compare their Z to") or symbolic meaning
        ("What do X represent", "What does X stand for"). KEEP memories
        that describe the SHARED activity/metaphor or symbolic
        interpretation. Prefer sentences with "represents", "symbolizes",
        "stands for", "like a/an", "compared to", "is just like".
        Do NOT pick individual descriptions of A's Z and B's Z separately
        when a shared metaphor exists in the pool.

Target: 5-15 memories kept. If you keep more than 20 you are NOT being
aggressive enough. Floor: keep AT LEAST 5 — anything fewer is auto-padded
with reranker top candidates downstream, which dilutes YOUR choices. Make
yours the 5 that matter.

Return JSON only:
{{"keep": ["memory_id_1", "memory_id_2"]}}

Question: {question}
Sub-questions:
{sub_questions}

Candidates:
{candidates}

Currently selected ids: {currently_selected}

Return only the pruned list of memory_ids:
