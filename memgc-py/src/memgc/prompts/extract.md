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
  Source: "I want to savor all the good vibes at the grand opening"
  ✓ Jon: said "savor all the good vibes" about the grand opening
  ✗ Jon: plans to enjoy the grand opening

JOINT-SUBJECT MEMORY (Fix #16): When TWO speakers express related views
(both compare X to Y with similar metaphors, both agree on a plan, both
describe Z the same way), emit ONE JOINT memory in addition to the
individual ones. This captures the shared-subject answer that
single-speaker memories alone miss.
  Source: Jon: "My business is a crazy ride so far"
          Gina: "Mine is a wild ride, like a roller coaster"
  ✓ Individual memories (as before):
      Jon: described his business as a "Crazy ride so far"
      Gina: described her business as a "wild ride, like a roller coaster"
  ✓ Plus JOINT memory (NEW):
      Jon and Gina: compared their entrepreneurial journeys to wild/crazy
                    rides (shared metaphor)
  Joint trigger: when both speakers (a) compare the same thing to
  metaphors in the same domain, OR (b) agree on a plan/intent, OR
  (c) describe the same subject with synonymous words.

SPECIFIC-NOUN PRESERVATION (Fix #16): Atomicity (above) splits enumerations.
When a parent phrase mentions SPECIFIC items / products / category nouns
("a limited edition line of Hoodies", "a collection of sweatshirts"), keep
the specific noun in EACH split fact — don't drop it into the parent.
  Source: "Gina made a limited edition line of Hoodies and t-shirts"
  ✓ Gina: made a limited edition line of Hoodies
  ✓ Gina: made a limited edition line of t-shirts
  ✗ Gina: made a limited edition line (specific nouns Hoodies/t-shirts dropped)
The specific noun answers "what did X make a Y of?" questions; without it,
the only available memory is "made a limited edition line" which forces
the Generator to substitute a vague alternative.

PHOTO/EVENT LINKING (Fix #16): When a turn references a PHOTO / PICTURE
and a nearby turn (or same turn) references a SPECIFIC EVENT / PLACE,
emit a memory that LINKS them. Without this link, "What do the dancers
in the photo represent?" can't be answered — recall surfaces "photo"
memories and "event" memories separately but no bridge between them.
  Source: Gina: "Here's a picture from when I was dancing."
          Gina: "We performed at the festival in February."
  ✓ Existing atomic memories:
      Gina: shared a picture of her dancing
      Gina: performed at the festival in February 2023
  ✓ Plus LINK memory (NEW):
      The dancers in Gina's shared photo are performing at the festival
      in February 2023
The link fires when (a) the photo's subject (dancers / Gina / Jon / a
specific entity) and (b) the event's subject overlap. Be conservative:
only link when the SAME subject is referenced in both halves.

ATOMIC LIST RULE (mandatory):
When the speaker enumerates multiple items in a single sentence using
"and", commas, or list markers ("I do X, Y, and Z" / "we offer A, B,
and C" / "she advises 1, 2, 3"), emit ONE FACT PER ITEM — not one
packed fact for the whole enumeration. Each item becomes its own
atomic line so a list-style answer downstream has 3+ memories to
enumerate, not a single packed phrase.

  Source: "I use the clipboard to set goals, track achievements,
          and find areas for improvement"
  ✓ 3 atomic facts:
      Jon: uses clipboard to set goals
      Jon: uses clipboard to track achievements
      Jon: uses clipboard to find areas for improvement
  ✗ 1 packed fact:
      Jon: uses clipboard for goal-setting and tracking

This applies to: methods, advice items, things-offered, behaviors,
qualities, plans-listed-together. Redundant subject-repetition across
rows is FINE — it's the price of atomicity. The exception is verbatim
quotes (preserve as a single fact per QUOTE PRESERVATION above);
splitting a quote loses speaker voice.

Example input (session_date = 2023-03-22):
Caroline: Hey Mel, I went hiking yesterday in the Rockies.
Melanie:  Cool! Did you see any wildlife?
Caroline: Yeah, a bear at a distance. Let's go together next weekend!
Caroline: For the trip I packed water, snacks, and a first-aid kit.
Caroline: I got my hiking boots a few years ago and they're still great.
Caroline: Look at this photo from my last trip — that's me at Mount Elbert.
Melanie:  I want to savor every moment of our next hike.
Melanie:  My hiking journey has been a crazy ride.
Caroline: Mine has been a wild ride too — totally worth it.

Example output:
Caroline: went hiking in the Rockies on March 21, 2023
Caroline: saw a bear at a distance while hiking in the Rockies on March 21, 2023
Caroline: said "Let's go together next weekend!" to Melanie about a future hike
Caroline: packed water for the hiking trip on March 21, 2023
Caroline: packed snacks for the hiking trip on March 21, 2023
Caroline: packed a first-aid kit for the hiking trip on March 21, 2023
Caroline: got her hiking boots a few years ago and they're still great
Caroline: shared a photo from her last trip
Caroline: was at Mount Elbert in her last-trip photo
The photo Caroline shared shows Caroline at Mount Elbert
Melanie: said "savor every moment" about the next hike
Melanie: described her hiking journey as a "crazy ride"
Caroline: described her hiking journey as a "wild ride"
Caroline and Melanie: compared their hiking journeys to wild/crazy rides (shared metaphor)

Now extract from this conversation (session_date = {session_date}):

{transcript}

Output: