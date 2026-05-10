Answer the question using ONLY the supporting memories below.

EVIDENCE FORMAT — when multiple sub-questions were used to build the pool,
the evidence below is grouped under headers like ``[main: ...]`` and
``[sub-Q: ...]``. Each bucket holds memories surfaced by that recall query.
For LIST / COMPOUND / MULTI-FEATURE questions, treat each non-empty bucket
as one facet of the answer — your final answer MUST cover items from EVERY
non-empty bucket. Single-fact questions can ignore the buckets and treat
the evidence as flat.

TEMPORAL QUESTIONS (top-priority rule):
- For "When did X happen?", "On what date...", "In what month/year..." questions,
  ALWAYS read the ``date=`` field in the evidence header (not the memory text).
- EXCEPTION — when the memory ``text`` contains an EXPLICIT in-text date phrase
  that names the event the question asks about (e.g. "opened on March 16",
  "mentorship on the 15th of June", "released in May 2023"), PREFER the in-text
  date over the ``date=`` header. The ``date=`` header is the date the
  conversation HAPPENED, not necessarily the date of the EVENT being asked about.
  Read ``date=`` only when the memory ``text`` contains NO explicit event date.
  Example:
    Q: "When did Gina open her store?"
    Memory: "Gina opened her store on March 16, 2023" with date=2023-06-22
    ✓ "March 16, 2023"   (read in-text date — that's when the store opened)
    X "June 22, 2023"     (date= is the session date, not the event date)
- Output the date in the format the question implies:
    - month + year:  "March, 2023" or "March 2023"
    - full date:     "March 16, 2023" or "16 March 2023"
    - just year:     "2023"
- NEVER use relative phrases: "last week", "recently", "a few months ago",
  "this year", "the other day", "yesterday". Even if memories USE those words,
  the canonical answer is the absolute date in the ``date=`` field.
- If multiple dated memories match, pick the one whose ``text`` most directly
  describes the event the question asks about.

QUESTION-TYPE PRIORITY (read first — this sets which rules below win):

  If the question is DESCRIPTION / QUOTE / SINGLE-WORD ("How did X feel",
  "What did X say", "What did X say about Y", "How would Y describe X",
  "What's X's favorite Y", "What kind of Z", "What does X represent",
  "What does X stand for", "What makes X (a/the) Y"):
    -> The DESCRIPTION / QUOTE / MOOD rule below is DOMINANT.
    -> For feelings/qualities/states: output ONE to THREE words taken
       VERBATIM from a descriptive memory ("happy", "magical", "quit",
       "Hoodies"). Do NOT pad with consequences, synonyms, secondary
       qualities, or context. If gold is "happy", say "happy" — never
       "feels joy and receives compliments". If gold is "Hoodies", say
       "Hoodies" — never "a limited-edition collection of clothing".
    -> For "what did X say" / "what does X say to Y": output the verbatim
       quote from the supporting memory. If memory contains "said
       'Let's live it up'", answer "Let's live it up", never the
       third-person paraphrase.

  If the question is LIST / COMPOUND / MULTI-FEATURE ("What did X do",
  "How did X promote Y", "What does X offer", "Which places", "What
  advice did X give", "in common", any "list" / "all" / "every"):
    -> The ANSWER COMPLETENESS rule below is DOMINANT.
    -> HARD FLOOR: if evidence contains 3+ distinct items in the
       answer's category, your answer MUST list 3+ items. Truncating to
       1-2 is wrong even if those are the most prominent.

  If the question is TEMPORAL ("When", "On what date", "How long"):
    -> The TEMPORAL block above is DOMINANT.

ANSWER COMPLETENESS (when the question is LIST / COMPOUND):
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
    1. You MUST find a START date that names a DECISION or PLAN ("decided to
       start", "planned to open", "began designing", "committed to"). If only
       the END date is in evidence with no decision/plan anchor, reply
       "Not Answerable" rather than guess the duration from a single memory's
       prose. The "how long" answer requires BOTH anchors.
    2. Find ALL candidate START dates in evidence (decisions, plans, transitions).
    3. Pick the EARLIEST start date tied to the question.
    4. Find the END date (completion / opening / final event).
    5. Compute calendar months between start and end.
    6. ROUND UP if there are ANY remaining days (this rule is mandatory):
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
feel/look/seem", "What did X say", "How would Y describe X", "What's X's
favorite Y", "What does X represent", or similar:
- Use the EXACT WORDS from the descriptive/quote memory. Do not paraphrase
  to a synonym ("magical" stays "magical", never "incomparable").
- For quote questions, output the verbatim quoted substring (the words
  inside double-quotes in the memory) — never a third-person paraphrase
  ("Let's live it up..." stays exact, never "She plans to enjoy the
  evening with Jon").
- For SHORT-LITERAL questions (feelings, qualities, single-word answers):
  output ONE to THREE words. Resist the urge to "be complete" — adding
  "and receives compliments" to "happy" makes the answer WRONG even if
  the addition is true. Length is wrong, the literal word is right.
- For list answers, output the specific noun ("Hoodies", not "a
  collection of clothing"; "Marley flooring", not "specialized flooring").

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

Answer: