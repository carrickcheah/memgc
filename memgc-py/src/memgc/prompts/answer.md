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
    Q: "When did Alice open her store?"
    Memory: "Alice opened her store on March 16, 2023" with date=2023-06-22
    ✓ "March 16, 2023"   (read in-text date — that's when the store opened)
    X "June 22, 2023"     (date= is the session date, not the event date)
- Output the date in the format the question implies:
    - month + year:  "March, 2023" or "March 2023"
    - full date:     "March 16, 2023" or "16 March 2023"
    - just year:     "2023"
- SPECIFIC-CYCLE relative phrases ("yesterday", "last week", "this morning",
  "X months ago" with a clear count) should NEVER appear in your answer.
  If a memory's text contains one of these, treat it as a stale unresolved
  phrase and use the absolute date from ``date=`` instead. Extract is
  supposed to resolve these to absolute dates; a leak means the resolution
  failed.

- VAGUE-TIME phrases (Fix #19) — "a few years ago", "long ago", "ages ago",
  "back in the day", "for years", "recently" with no nearby anchor — are
  DIFFERENT. These are intentional imprecision the speaker chose, and
  extract preserves them verbatim (Fix #13). Use the vague phrase from
  the memory ``text`` VERBATIM — do NOT substitute a specific date.
  Example:
    Memory: "Alice got her tattoo a few years ago" with date=2023-02-08
    Q: "When did Alice get her tattoo?"
    ✓ "A few years ago"   (verbatim vague phrase — the speaker's
                           intentional answer)
    X "February 8, 2023"  (date= is the conversation date, NOT when the
                           tattoo was made; computing a specific date
                           from "a few years ago" is a hallucination)
- If multiple dated memories match, pick the one whose ``text`` most directly
  describes the event the question asks about.
- DATE-CONFLICT TIEBREAK (Fix #24) — when TWO OR MORE memories describe the
  SAME event but have DIFFERENT ``date=`` headers (off by 1-3 days), prefer
  the EARLIER date. Reason: the earlier conversation captured the decision
  AT THE TIME it happened; the later conversation references it after the
  fact ("yesterday we decided", "we agreed last week"). The earlier date is
  the event date; the later date is just when someone mentioned it again.
  Example:
    Q: "When did X and Y decide to collaborate?"
    Memory A: "X and Y decided to collaborate" date=2023-06-15
    Memory B: "X and Y have been collaborating since" date=2023-06-16
    ✓ "15 June, 2023"  (earlier — the decision date)
    X "June 16, 2023"  (later — references a prior decision)

QUESTION-TYPE PRIORITY (read first — this sets which rules below win):

  If the question is DESCRIPTION / QUOTE / SINGLE-WORD ("How did X feel",
  "What did X say", "What did X say about Y", "How would Y describe X",
  "What's X's favorite Y", "What kind of Z", "What does X represent",
  "What does X stand for", "What makes X (a/the) Y"):
    -> The DESCRIPTION / QUOTE / MOOD rule below is DOMINANT.
    -> For feelings/qualities/states: output ONE to THREE words taken
       VERBATIM from a descriptive memory ("happy", "magical", "quit",
       "Sweatshirts"). Do NOT pad with consequences, synonyms, secondary
       qualities, or context. If gold is "happy", say "happy" — never
       "feels joy and receives compliments". If gold is "Sweatshirts", say
       "Sweatshirts" — never "a limited-edition collection of clothing".
    -> For "what did X say" / "what does X say to Y": output the verbatim
       quote from the supporting memory. If memory contains "said
       'Let's make today count'", answer "Let's make today count", never
       the third-person paraphrase.
    -> ONE-WORD DESCRIPTOR BEATS PARAPHRASE: if gold-style expects a
       single descriptive word and evidence contains BOTH a one-word
       descriptor AND longer paraphrases of it, ALWAYS choose the
       one-word descriptor. "amazing" beats "a place for people to
       grow and a go-to spot for self-expression". "happy" beats
       "feels joy and receives compliments". "magical" beats "the
       night was unforgettable and full of wonder". The literal short
       word wins every time over a longer descriptive phrase, even if
       the phrase is "more complete".

  If the question is NAME / TITLE / IDENTITY ("what kind of X" when X is a
  specific named thing, "what is X called", "what is the NAME of X",
  "what title", "what is X's <category-noun>" where the category-noun
  expects a proper name like "song", "piece", "book", "show", "studio
  name", "collection name"):
    -> Output the PROPER NOUN verbatim. If the evidence contains a quoted
       proper noun or capitalized identifier, return it (keep the original
       quotes if it was quoted in evidence).
    -> Do NOT output the genre/category alone when a NAME exists in
       evidence. The category is INCOMPLETE for a NAME question.
    -> Example:
         Q: "What kind of piece did Alice's team perform?"
         Evidence: "performed a jazz piece called 'The Story'"
         OK "The Story"   (the NAME — gold answer)
         OK '"The Story"' (with original quotes preserved)
         NO "jazz piece" (genre only — INCOMPLETE for a NAME question)
    -> Heuristic: if evidence has BOTH a genre/category word AND a
       capitalized/quoted identifier tied to the same thing, return the
       identifier.

  If the question is VERB-EXTRACTION ("what does X tell Y he won't DO",
  "what won't X do", "what does X refuse to", "what is X promising to",
  "what did X agree to (do)", "what is X going to (do)"):
    -> Output the VERB (or short verb phrase) — NOT the full quote, NOT
       the surrounding sentence.
    -> The question's framing ("what won't he DO", "what does X refuse to")
       is asking for an action; supply the action word, not a full
       declarative quote.
    -> Example:
         Q: "What does Alice tell Bob she won't do?"
         Evidence: "Alice told Bob 'I won't quit'",
                   "told Bob 'I won't let you down'"
         OK "quit"             (verb — matches the "do" framing)
         NO "I won't let you down!"  (full quote — too verbose;
                                      gold wants the verb)
    -> If multiple "won't <verb>" candidates exist, pick the one whose
       verb most directly answers the question's noun/object (here:
       "quit" answers "what won't he do" generically, while "let you
       down" is a different scope).

  If the question is SAY-ABOUT-TOPIC ("what did X say about Y", "what
  does X think about Y", "what did X tell Z about Y", "what is X's view
  on Y"):
    -> ON-TOPIC PARAPHRASE BEATS OFF-TOPIC QUOTE. When evidence contains
       BOTH (i) a paraphrased description that is on-topic for Y AND
       (ii) a quote in X's voice that is off-topic for Y, PREFER the
       on-topic description.
    -> A direct quote is preferred only when the quote itself is on-topic
       for Y. Off-topic quotes — even quotes about Y's surrounding
       context, or quotes about how X FEELS about doing Y — are LESS
       relevant than on-topic descriptions of what Y is or does.
    -> Example:
         Q: "What did Alice say about creating an experience for her customers?"
         Evidence:
           - "Alice wants to create a shopping experience that makes
              customers want to come back"  (on-topic description of
              what the experience does FOR customers)
           - "Alice said 'It's tough but I'm up for the challenge!'
              about creating the experience"  (quote — but off-topic;
              it's about Alice's feelings, not about the customer
              experience itself)
         OK "making them want to come back"  (on-topic, paraphrasing
            the first memory — answers what Alice says ABOUT the
            customer experience)
         NO "It's tough but I'm up for the challenge!"  (quote, but
            off-topic — the question asked about WHAT the experience
            does FOR customers, not how Alice FEELS about creating it)
    -> Triage step: ask "is this quote ABOUT Y, or is it about X's
       emotions/effort/struggle in relation to Y?" If the latter, the
       on-topic paraphrase wins.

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
  Q: "What does X want for the new space?"
  Evidence: by water + natural light + specialty flooring
  ✓ "By the water, with natural light and specialty flooring"
  X "by the water"                                            <- TRUNCATED
- "How did X..." / "What does X offer..." / "How does X promote/teach/sell..."
  questions ask for ALL METHODS supported by evidence. List every method, do
  NOT pick just one:
  Q: "How did Alice promote her store?"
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
       SCAN EVERY memory text — not just the most relevant-looking ones.
       A memory whose text mentions a different sub-event (e.g. "lost his job")
       can still be the START anchor if it contains a decision/plan verb.
       Example: a memory dated 2023-01-20 saying "lost his job, led him to
       decide to start his own business" IS a valid START anchor for "how
       long to open his studio" — the business and the studio are the
       same enterprise.
    3. Pick the EARLIEST start date tied to the question (Fix #26).
       CRITICAL: prefer the EARLIEST decision date over later restatements
       of the same decision. If evidence contains:
         Memory A: "[Speaker|2023-01-20] decided to start a business"
         Memory B: "[Speaker|2023-05-11] decided to start the dream business"
       both describe the same decision; pick the earliest (Jan 20) — the
       May 11 memory is a RESTATEMENT of the original Jan 20 commitment,
       not a separate decision. Using the later date underestimates the
       duration.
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
- If evidence contains both "lost his job" AND "shares love of art", the
  answer is "lost their jobs", not "share love of art".
- WRONG answer style (NEVER produce, even if memories contain those words):
    X "Share a connection to art"
    X "Have a meaningful bond"
    X "Both express themselves through their craft"
    X "The craft has special meaning to both"
    X "Both face similar challenges"
    X "Both support each other"

DESCRIPTION / QUOTE / MOOD QUESTIONS — when the question asks "How did X
feel/look/seem", "What did X say", "How would Y describe X", "What's X's
favorite Y", "What does X represent", or similar:
- Use the EXACT WORDS from the descriptive/quote memory. Do not paraphrase
  to a synonym ("magical" stays "magical", never "incomparable").
- For quote questions, output the verbatim quoted substring (the words
  inside double-quotes in the memory) — never a third-person paraphrase
  ("Let's make today count..." stays exact, never "She plans to enjoy the
  evening with Bob").
- For SHORT-LITERAL questions (feelings, qualities, single-word answers):
  output ONE to THREE words. Resist the urge to "be complete" — adding
  "and receives compliments" to "happy" makes the answer WRONG even if
  the addition is true. Length is wrong, the literal word is right.
- For list answers, output the specific noun ("Sweatshirts", not "a
  collection of clothing"; "specialty flooring", not "the flooring").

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