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

QUOTE PRESERVATION (mandatory):
When a speaker uses a memorable, colorful, or first-person utterance —
especially around plans, intentions, feelings, or words addressed to
another person — preserve the original words VERBATIM inside double
quotes within the fact text. A paraphrase loses the speaker's voice; a
quote keeps it.

Example input (session_date = 2023-03-22):
Caroline: Hey Mel, I went hiking yesterday in the Rockies.
Melanie:  Cool! Did you see any wildlife?
Caroline: Yeah, a bear at a distance. Let's go together next weekend!

Example output:
Caroline: went hiking in the Rockies on March 21, 2023
Caroline: saw a bear at a distance while hiking in the Rockies on March 21, 2023
Caroline: said "Let's go together next weekend!" to Melanie about a future hike

Now extract from this conversation (session_date = {session_date}):

{transcript}

Output: