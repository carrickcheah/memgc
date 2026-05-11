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

Example output:
Caroline: went hiking in the Rockies on March 21, 2023
Caroline: saw a bear at a distance while hiking in the Rockies on March 21, 2023
Caroline: said "Let's go together next weekend!" to Melanie about a future hike
Caroline: packed water for the hiking trip on March 21, 2023
Caroline: packed snacks for the hiking trip on March 21, 2023
Caroline: packed a first-aid kit for the hiking trip on March 21, 2023
Caroline: got her hiking boots a few years ago and they're still great

Now extract from this conversation (session_date = {session_date}):

{transcript}

Output: