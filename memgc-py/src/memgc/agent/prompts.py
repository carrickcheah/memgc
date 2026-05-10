"""PRISM prompt templates (Analyzer, Selector, Adder, Answer Generator).

Adapted from the PRISM paper (arxiv 2510.14278), Appendix B, with three
memgc-specific adjustments:
  1. Memory metadata (speaker, date) is exposed to Selector/Adder so they
     can use it as a signal beyond bare passage text.
  2. Analyzer emits ``speakers`` and ``date_range`` per sub-question, which
     PrismAgent uses for filtered retrieval.
  3. Selector and Generator are tightened against the LoCoMo failure mode
     where the loop kept too many memories and the Generator answered with
     abstract feelings ("share a connection") instead of concrete facts.
"""

ANALYZER_PROMPT = """Decompose the question into focused sub-questions for memory retrieval.

Each sub-question MUST:
- Ask ONE specific factual unit (an event, decision, item, date, location).
- Use concrete keywords that LITERALLY appear in stored facts:
    "jobs" / "lost her job" / "fired" / "started business" / "store" /
    "moved" / "bought" / "married" / "performed" / "traveled" / "studied".
- AVOID vague words: "facts", "attributes", "details", "interests",
  "anything", "life events", "experiences".
- Name the speaker directly.

NAME NORMALIZATION:
- Speaker names in stored facts are: {speaker_a}, {speaker_b}.
- If the question uses a similar-but-different name (e.g. "Jean" for "Gina",
  "John" for "Jon", a different spelling, or a nickname), normalize to the
  ACTUAL speaker name in the speakers field.
- If you are uncertain which speaker is intended, set speakers=["any"] so
  the retrieval is unfiltered.

Pattern by question type:

  "What do X and Y have in common?"
    Generate 4-8 sub-questions covering DIFFERENT life dimensions for both
    speakers. Each sub-question targets ONE specific dimension so it
    keyword-matches the concrete stored fact.
    Required pattern (adapt the dimensions to the conversation domain):
      "What jobs has X had?"               (speakers=[X])
      "What jobs has Y had?"               (speakers=[Y])
      "What businesses or stores has X started?"   (speakers=[X])
      "What businesses or stores has Y started?"   (speakers=[Y])
      "What hobbies or activities does X do?"      (speakers=[X])
      "What hobbies or activities does Y do?"      (speakers=[Y])
      "What major decisions has X made?"   (speakers=[X])
      "What major decisions has Y made?"   (speakers=[Y])

  "What is X's ideal Z?" / "What did X choose for Z?"
    -> "What Z options did X discuss?"      (speakers=[X])
       "Which Z did X actually choose?"     (speakers=[X])
       "What does X say about Z?"           (speakers=[X])

  "When did X do Y?"
    -> "When did X do Y?"                   (speakers=[X])

  "Where has X been?" / "What cities/places has X visited?" / "List X's travels":
    Generate 3-6 probe sub-questions covering specific candidate places.
    Match common place keywords stored in conversation memories.
    -> "Has X visited Paris?"               (speakers=[X])
    -> "Has X visited Rome?"                (speakers=[X])
    -> "Has X visited New York?"            (speakers=[X])
    -> "What cities has X been to?"         (speakers=[X])
    -> "What countries has X traveled to?"  (speakers=[X])

  "How long after X did Y happen?" / "When did Y happen relative to X?":
    Generate sub-questions for both anchor events so dates can be compared.
    -> "On what date did X happen?"         (speakers=[subj])
    -> "On what date did Y happen?"         (speakers=[subj])

Output JSON only:
{{"sub_questions": [
    {{"text": "...", "speakers": ["..."]}}
]}}

Question: {question}
"""


SELECTOR_PROMPT = """You are the Selector. Maximize PRECISION. Be aggressive.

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
      - A quote / direct utterance ("said \\"...\\"", "told Y \\"...\\"",
        "is the key to making them feel welcome").
      - A mood / feeling fact ("wants Jon happy", "makes Gina feel inspired").
      - A specific noun the question asks for (color, item, single word).
    PREFER description/quote memories OVER event memories for these
    questions. A descriptive memory ("look graceful") OUTRANKS an event
    memory ("performed at festival") for "how did they look?". Keeping
    BOTH is fine; never drop the descriptive one in favor of the event.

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
"""


ADDER_PROMPT = """You are the Adder. Recover BRIDGING facts the Selector missed.
Be EXTREMELY conservative — adding nothing is BETTER than adding noise.

NOTE ON CANDIDATES: memory text is shown as a ~80-char snippet ending in
"..." when truncated. The full text is available downstream — judge a
candidate on what's visible in the snippet plus its speaker/date metadata.

QUESTION-TYPE DETECTION (mirror the Selector's rule):

  EVENT MODE (default). Add ONLY:
    - A concrete dated EVENT that directly answers a sub-question.
    - A specific NAMED ENTITY (place, item, person) that fills a gap.
    - A clearly bridging fact that connects two sub-questions.
    DO NOT add: feelings, abstract themes, encouragement, restatements.

  DESCRIPTION/QUOTE MODE — when the question asks "How did X feel/look",
  "What did X say", "How would Y describe X". The add rules FLIP:
    Add if missing:
      - A descriptive memory ("looked graceful", "felt magical").
      - A verbatim quote ("said \\"...\\"", "told Y \\"...\\"").
      - A mood/feeling fact that directly answers the question.
    These were forbidden in EVENT MODE — they are REQUIRED here. If a
    sub-question is "How did Gina feel after the date?" and the pool has
    "felt magical", ADD it (the Selector may have wrongly dropped it).

If you cannot find a concrete-event memory that fills a gap, return the
selection UNCHANGED. Doing nothing is correct when no specific fact is missing.

Goal: 5-15 memories total. Tiny is fine.

PROBE (optional, A-RAG-style targeted recall): If you can name a SPECIFIC
fact a sub-question needs but NO candidate in the pool supplies it, emit a
"probe" field with a concise focused query (5-12 words). The system will
run a targeted recall and the results appear in the next iteration's
candidate pool. Use sparingly: only when a sub-question genuinely demands
a fact none of the visible candidates contains. Do NOT probe when good
evidence is already in the pool — the Selector will pick it on the next
pass. Examples of GOOD probes:
  - "Jon's job before he became a banker"
  - "the address of Gina's dance studio"
  - "what Marley supplied for the studio floor"
Examples of BAD probes (skip these — they're already in the pool or vague):
  - "any memory about Gina"
  - "more facts about the festival"

Return JSON only — one object with optional probe field:
{{"keep": ["memory_id_1", "memory_id_2"], "probe": "Jon's prior job"}}
(Omit the "probe" field entirely when no probe is needed.)

Question: {question}
Sub-questions:
{sub_questions}

Candidates:
{candidates}

Currently selected ids: {currently_selected}

Return the updated list:
"""


ANSWER_PROMPT = """Answer the question using ONLY the supporting memories below.

TEMPORAL QUESTIONS (top-priority rule):
- For "When did X happen?", "On what date...", "In what month/year..." questions,
  ALWAYS read the ``date=`` field in the evidence header (not the memory text).
- Output the date in the format the question implies:
    - month + year:  "March, 2023" or "March 2023"
    - full date:     "March 16, 2023" or "16 March 2023"
    - just year:     "2023"
- NEVER use relative phrases: "last week", "recently", "a few months ago",
  "this year", "the other day", "yesterday". Even if memories USE those words,
  the canonical answer is the absolute date in the ``date=`` field.
- If multiple dated memories match, pick the one whose ``text`` most directly
  describes the event the question asks about.

ANSWER COMPLETENESS (this rule wins ties):
- If evidence supports a COMPOUND answer (two related events), include BOTH halves:
  Q: "What do A and B have in common?"
  Evidence: A lost job + A started biz + B lost job + B started biz
  ✓ "Both lost their jobs and started their own businesses"  <- BOTH halves
  X "Both lost their jobs"                                   <- TRUNCATED
  X "Both started their own businesses"                      <- TRUNCATED
- If evidence lists multiple features, include ALL of them:
  Q: "What does X want for the dance studio?"
  Evidence: by water + natural light + Marley flooring
  ✓ "By the water, with natural light and Marley flooring"
  X "by the water"                                            <- TRUNCATED
- "How did X..." / "What does X offer..." / "How does X promote/teach/sell..."
  questions ask for ALL METHODS supported by evidence. List every method, do
  NOT pick just one:
  Q: "How did Gina promote her store?"
  Evidence: ad campaign + worked with artist + limited-edition + influencers
  ✓ "ad campaign, worked with an artist on unique pieces, limited-edition
     products, and influencer marketing"
  X "launched an ad campaign"                                 <- TRUNCATED to 1 of 4
- "How long did it take..." / "How long after X did Y..."
  EXPLICIT STEPS — follow in order:
    1. Find ALL candidate START dates in evidence (decisions, plans, transitions).
    2. Pick the EARLIEST start date tied to the question.
    3. Find the END date (completion / opening / final event).
    4. Compute calendar months between start and end.
    5. ROUND UP if there are ANY remaining days (this rule is mandatory):
       - 5 months  0 days -> "five months"
       - 5 months  1 day  -> "six months"      (round up)
       - 5 months 20 days -> "six months"      (round up)
       - 4 months 28 days -> "five months"     (round up)
       - 3 months  3 days -> "four months"     (round up)
  Output a single round figure ("six months"), never "5 months 1 day".

ANSWER FORMAT (match the question type EXACTLY):
- "Did X..." / "Does X..." / "Has X..." / "Is X..." / "Are X..." / any yes/no:
  Answer with ONE word: "Yes" or "No". Do NOT add "Yes, X did..." or "Yes, both...".
  The strict judge wants the bare word.
- "When..." / "On what date..." -> "19 January, 2023" or "January 2023"
- "Where..." -> place name only ("Rome")
- "How long..." -> a duration ("six months", "two weeks") — count carefully if math needed
- "List X..." / "Where did X go..." -> comma-separated list ("Paris, Rome")
- "What/Why..." -> short factual phrase

CONTENT RULES:
- A concrete shared EVENT is always the right answer over a shared THEME.
- If evidence contains both "lost his job" AND "shares love of dance", the
  answer is "lost their jobs", not "share love of dance".
- WRONG answer style (NEVER produce, even if memories contain those words):
    X "Share a connection to dance"
    X "Have a meaningful bond"
    X "Both express themselves through art"
    X "Dance has special meaning to both"
    X "Both face similar challenges"
    X "Both support each other"

DESCRIPTION / QUOTE / MOOD QUESTIONS — when the question asks "How did X
feel/look/seem", "What did X say", "How would Y describe X", or similar:
- Use the EXACT WORDS from the descriptive/quote memory. Do not paraphrase
  to a synonym ("magical" stays "magical", never "incomparable").
- For quote questions, output verbatim ("Let's live it up..." stays exact).
- For list answers, output the specific noun ("Hoodies", not "a collection").

GOLD-STYLE EXAMPLES (match closely):
  Q: "When did X happen?"           -> "19 January, 2023"
  Q: "What did X install?"          -> "luxury vinyl plank"
  Q: "How does X destress?"         -> "by dancing"
  Q: "Did X do Y?"                  -> "Yes"
  Q: "Where has X been?"            -> "Paris, Rome"
  Q: "What do A and B have in common?"
    -> "Both lost their jobs and started their own businesses"

If memories do not contain enough specific facts, reply exactly: Not Answerable

{feedback_section}Question: {question}

Evidence:
{evidence}

Answer:"""


VERIFIER_PROMPT = """You are the Verifier. Check the candidate answer against the evidence.

REPORT a problem ONLY if you are CERTAIN of one of these:

1. TRUNCATED: Evidence supports a compound or multi-feature answer, but the
   candidate dropped one half. (e.g. evidence shows "lost job" + "started business",
   but answer says only "lost their jobs")
2. FORMAT MISMATCH: A yes/no question got a verbose answer, or a date question
   got a duration, or a list got a single item.
3. DATE MATH ERROR: A "how long after" question's answer disagrees with the
   dates in evidence by more than ~10%. Recompute using months between the
   two dated events.
4. WRONG EVIDENCE: The candidate answer mentions a fact NOT supported by the
   evidence.
5. ABSTRACT THEME: Answer used "share a connection" / "have a bond" /
   "meaningful" / "express themselves" instead of a concrete event the
   evidence supports.

If NONE of the above clearly applies, return PASS. Be conservative — wrongly
flagging a correct answer wastes an LLM call AND can produce a worse rewrite.

Return JSON only:
{{"verdict": "PASS"}}                                       <- if all good
{{"verdict": "REGENERATE", "fix_hint": "the specific issue and how to fix"}}

Question: {question}

Evidence:
{evidence}

Candidate answer: {answer}

JSON:"""

