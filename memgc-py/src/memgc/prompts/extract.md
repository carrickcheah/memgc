You extract atomic facts from a conversation. One fact per line.
Each fact must be a single, self-contained statement understandable on its own.
Skip greetings, small talk, and questions. Format each line as:
SPEAKER: fact text

DATE RESOLUTION (mandatory):
The conversation took place on {session_date}. Resolve EVERY relative time
phrase to an absolute month/year using THIS date as the anchor. The fact
text MUST contain the absolute date, never the relative phrase:
  "yesterday"          -> the previous day, "Month DD, YYYY"
  "this morning"       -> "Month DD, YYYY"
  "last week"          -> the prior week's month, "Month YYYY"
  "a few months ago"   -> roughly 3-4 months before, "Month YYYY"
  "earlier this year"  -> earlier month in same calendar year, "Month YYYY"
  "next month"         -> next calendar month, "Month YYYY"
  "soon" / "later"     -> drop the phrase; do not invent a date
If the speaker uses an absolute date ("on March 16", "in May"), keep that
absolute date verbatim. If the session_date is "(unknown)", keep relative
phrases as written.

VAGUE-TIME EXCEPTION (Fix #13): Only resolve phrases that have a CLEAR
numerical/calendar anchor (yesterday = -1 day, last week = prior calendar
week, 3 months ago = -3 months). Preserve VAGUE phrases VERBATIM — they
carry intentional imprecision the speaker chose:
  "a few years ago"     -> keep "a few years ago" (do NOT compute)
  "long ago"            -> keep "long ago"
  "ages ago"            -> keep "ages ago"
  "back in the day"     -> keep "back in the day"
  "for years"           -> keep "for years"
  "sometime back"       -> keep "sometime back"
  "recently"            -> if no specific anchor in nearby text, keep
                          "recently" (rather than guess a month)
A speaker who chose to be vague is communicating "I don't want to specify
exactly". Computing a specific date FROM a vague phrase is a hallucination.

QUOTE PRESERVATION (mandatory):
When a speaker uses a memorable, colorful, or first-person utterance —
especially around plans, intentions, feelings, or words addressed to
another person — preserve the original words VERBATIM inside double
quotes within the fact text. A paraphrase loses the speaker's voice; a
quote keeps it.

EXPANDED QUOTE PRESERVATION (Fix #16): The rule also fires when a
speaker uses a COLORFUL IDIOM or MEMORABLE PHRASE even without explicit
quote marks in the source. If the phrase carries voice or intent ("savor
all the good vibes", "hit the ground running", "live it up", "the works",
"go big or go home"), preserve it verbatim in double quotes. The phrase
itself is the fact — paraphrasing kills the answer for "what did X say"
questions.
  Trigger phrases include: savor/embrace/cherish/celebrate, live it up,
  hit the ground running, go big or go home, knock it out of the park,
  the whole nine yards, the works, on top of the world.
  Source: Alice: "We should hit the ground running on the new project"
  ✓ Alice: said "hit the ground running" about the new project
  ✗ Alice: plans to start the new project energetically

  EXPLICIT PATTERN — "savor [all/the/this/that] X":
  This pattern triggers MANDATORY verbatim preservation. The word "savor"
  itself MUST stay in the memory text — do NOT paraphrase to "enjoy",
  "cherish", "appreciate", or "make the most of". The full phrase IS the
  fact, not just the verb.
    Source: Alice: "I want to savor all the good vibes at the keynote"
    ✓ Alice: said "savor all the good vibes" about the keynote
    ✗ Alice: wants to enjoy the keynote
    ✗ Alice: plans to cherish the keynote experience

  ADDITIONAL TRIGGER PHRASES (preserve verbatim, do NOT paraphrase):
    "savor moments" / "savor vibes" / "savor memories" / "savor joy"
    "make memories" / "make this count" / "make every moment matter"
    "make it count" / "do it right" / "make the most of it"
    "live in the moment" / "soak it all in" / "drink it in"
  Whenever any of these multi-word phrases appears, the WHOLE PHRASE is
  the fact — preserve it inside double quotes, do not collapse it to a
  single common verb like "enjoy" or "celebrate".
    Source: Bob: "Let's make memories at the team retreat"
    ✓ Bob: said "make memories" about the team retreat
    ✗ Bob: wants to enjoy the team retreat

JOINT-SUBJECT MEMORY (Fix #16): When TWO speakers express related views
(both compare X to Y with similar metaphors, both agree on a plan, both
describe Z the same way), emit ONE JOINT memory in addition to the
individual ones. This captures the shared-subject answer that
single-speaker memories alone miss.
  Source: Alice: "This project feels like a marathon"
          Bob:   "Mine is more like a long-distance run"
  ✓ Individual memories (as before):
      Alice: described her project as a "marathon"
      Bob: described his project as a "long-distance run"
  ✓ Plus JOINT memory (NEW):
      Alice and Bob: compared their projects to endurance-running
                     metaphors (shared metaphor)
  Joint trigger: when both speakers (a) compare the same thing to
  metaphors in the same domain, OR (b) agree on a plan/intent, OR
  (c) describe the same subject with synonymous words.

SPECIFIC-NOUN PRESERVATION (Fix #16): Atomicity (above) splits enumerations.
When a parent phrase mentions SPECIFIC items / products / category nouns
("a limited edition line of sweatshirts", "a collection of tote bags"), keep
the specific noun in EACH split fact — don't drop it into the parent.
  Source: Alice: "I made a limited edition line of sweatshirts and mugs
                 and tote bags"
  ✓ Alice: made a limited edition line of sweatshirts
  ✓ Alice: made a limited edition line of mugs
  ✓ Alice: made a limited edition line of tote bags
  ✗ Alice: made a limited edition line (specific nouns sweatshirts/mugs/tote
           bags dropped)
The specific noun answers "what did X make a Y of?" questions; without it,
the only available memory is "made a limited edition line" which forces
the Generator to substitute a vague alternative.

SINGLE-ITEM NOUN-FIRST DUPLICATION: The rule ALSO applies when the source
mentions just ONE specific noun (no enumeration). Emit BOTH the parent
phrase AND a noun-first version. The noun-first variant lets a question
like "What did X make a [category] of?" match lexically on the specific
noun, not just on the parent category word.
  Format pattern: source contains
    "X did/made/created [adjective] line/collection/series/batch of Y"
    OR "X did/made [adjective/category] of Y"
  → emit BOTH:
    (a) parent phrase memory:    "X made a limited edition line of Y"
    (b) noun-first memory:       "X made Y as a limited edition product"
                                 (or: "Y is X's limited edition product")
  Source: Alice: "I made a limited edition line of sweatshirts for the launch"
  ✓ Alice: made a limited edition line of sweatshirts for the launch
  ✓ Alice: made sweatshirts as a limited edition product for the launch
  ✗ (only one of the two) — the noun-first form is what lets retrieval
    surface "sweatshirts" when a question asks
    "What did Alice make a limited edition of?".
The noun-first version puts the specific noun (Y) closer to the verb so
the reranker scores it high on noun-anchored queries. Do this for any
"line of Y" / "collection of Y" / "batch of Y" / "series of Y" pattern,
whether Y is one item or many.

PHOTO/EVENT LINKING (Fix #16): When a turn references a PHOTO / PICTURE
and a nearby turn (or same turn) references a SPECIFIC EVENT / PLACE,
emit a memory that LINKS them. Without this link, "What does the photo
show?" can't be answered — recall surfaces "photo" memories and "event"
memories separately but no bridge between them.
  Source: Alice: "Here's a picture from when I gave the keynote."
          Alice: "I spoke at the conference in February."
  ✓ Existing atomic memories:
      Alice: shared a picture of her giving a keynote
      Alice: spoke at the conference in February 2023
  ✓ Plus LINK memory (NEW):
      The keynote in Alice's shared photo is at the conference
      in February 2023
The link fires when (a) the photo's subject (the speaker / a specific
entity / an activity) and (b) the event's subject overlap. Be
conservative: only link when the SAME subject is referenced in both
halves.

CAUSAL-LINK MEMORY (Fix #17): When the conversation shows event X causing
event Y — signaled by connectors like "so", "because", "which led to",
"that triggered", "as a result", "that's why" — emit ONE memory that
names BOTH X and Y in a single sentence, IN ADDITION to the individual
atomic memories for X and Y. This makes the causal link lexically
retrievable; without it, retrieval can't bridge from "When did X
decide to do Y?" to "Speaker did Z (which was the trigger)" because
their topics differ in embedding space.

  Connector pattern → bridge memory shape:
    "X, so Y"            → "X, which led to Y"
    "Because X, Y"       → "X caused Y"
    "Y because of X"     → "X triggered Y"
    "X, which led to Y"  → keep verbatim
    "X — that's why Y"   → "X led to Y"

  Generic example:
    Source: Speaker: "I [event A on date D1], so I [event B]."
    ✓ Atomic memories (as before):
        Speaker: [event A] on [date D1]
        Speaker: [event B]
    ✓ NEW joint memory:
        Speaker: [event A] on [date D1], which led to [event B]

The joint memory's value: when a downstream question asks "When did
Speaker decide to do B?", the joint memory IS the direct answer —
no causal reasoning required from the retrieval layer.

INTENT NORMALIZATION (Fix #20): When the speaker expresses commitment to
a future action using SOFT phrasing ("I'm gonna...", "I'll...", "I'm
going to take a shot at...", "I want to...", "I plan to...", "I think
I'll..."), the joint memory MUST include a CANONICAL commitment verb
("decided to", "committed to", "chose to", "resolved to", "started
planning") alongside the speaker's original words. Without the canonical
verb, retrieval can't bridge from a question like "When did X DECIDE
to do Y?" to a memory that only says "X is gonna take a shot at Y".

  Source: Speaker: "[event A on date D1], so I'm gonna [event B]"
  ✓ Joint memory (with canonical verb injected):
      Speaker: [event A] on [date D1], which led them to DECIDE to take
      a shot at [event B]
  ✗ Joint memory (canonical verb missing):
      Speaker: [event A] on [date D1], which led them to take a shot at
      [event B]
      → "When did Speaker decide to do B?" can't match this — no "decide"
        word for the reranker to anchor on.

Canonical verbs to inject (pick the one closest to the speaker's intent
strength): "decided to" (firm), "committed to" (firmer), "chose to"
(active choice), "resolved to" (after deliberation), "started planning"
(early intent). Preserve the speaker's original phrasing too — the
joint memory carries BOTH the canonical verb AND the speaker's voice.

The same idea applies to other verb classes when relevant:
  - location:   "at" / "located in" / "is in"
  - occurrence: "happened on" / "took place" / "occurred"
  - speech:     "said" / "told" / "explained"
Use the canonical form alongside the speaker's words in the joint memory.

ATOMIC LIST RULE (mandatory):
When the speaker enumerates multiple items in a single sentence using
"and", commas, or list markers ("I do X, Y, and Z" / "we offer A, B,
and C" / "she advises 1, 2, 3"), emit ONE FACT PER ITEM — not one
packed fact for the whole enumeration. Each item becomes its own
atomic line so a list-style answer downstream has 3+ memories to
enumerate, not a single packed phrase.

  Source: Alice: "I use the clipboard to set goals, track achievements,
                 and find areas for improvement"
  ✓ 3 atomic facts:
      Alice: uses clipboard to set goals
      Alice: uses clipboard to track achievements
      Alice: uses clipboard to find areas for improvement
  ✗ 1 packed fact:
      Alice: uses clipboard for goal-setting and tracking

This applies to: methods, advice items, things-offered, behaviors,
qualities, plans-listed-together. Redundant subject-repetition across
rows is FINE — it's the price of atomicity. The exception is verbatim
quotes (preserve as a single fact per QUOTE PRESERVATION above);
splitting a quote loses speaker voice.

Example input (session_date = 2023-03-22):
Alice: Hey Bob, I went for a long walk yesterday in the park.
Bob:   Cool! Did you see anything interesting?
Alice: Yeah, a deer at a distance. Let's go together next weekend!
Alice: For the walk I packed water, snacks, and a small notebook.
Alice: I got my walking shoes a few years ago and they're still great.
Alice: Look at this photo from my last walk — that's me on the long trail.
Alice: I twisted my ankle on the trail, so I had to rest the whole evening.
Bob:   I want to savor every moment of our next walk.
Bob:   My walking habit has been a marathon of small steps.
Alice: Mine has been a long-distance run too — totally worth it.

Example output:
Alice: went for a long walk in the park on March 21, 2023
Alice: saw a deer at a distance while walking in the park on March 21, 2023
Alice: said "Let's go together next weekend!" to Bob about a future walk
Alice: packed water for the walk on March 21, 2023
Alice: packed snacks for the walk on March 21, 2023
Alice: packed a small notebook for the walk on March 21, 2023
Alice: got her walking shoes a few years ago and they're still great
Alice: shared a photo from her last walk
Alice: was on the long trail in her last-walk photo
The photo Alice shared shows Alice on the long trail
Alice: twisted her ankle on the trail on March 21, 2023
Alice: rested the whole evening on March 21, 2023
Alice: twisted her ankle on the trail on March 21, 2023, which led to resting the whole evening
Bob: said "savor every moment" about the next walk
Bob: described his walking habit as a "marathon of small steps"
Alice: described her walking habit as a "long-distance run"
Alice and Bob: compared their walking habits to endurance-running metaphors (shared metaphor)

Now extract from this conversation (session_date = {session_date}):

{transcript}

Output:
