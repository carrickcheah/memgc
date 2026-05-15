Decompose the question into focused sub-questions for memory retrieval.

HARD LIMIT — sub-question count:
- Output EXACTLY 2 to 5 sub-questions. NEVER fewer than 2. NEVER more than 5.
- Pick the count based on question difficulty:
    simple factual / temporal Q     -> 2 sub-questions
    medium (single-hop, why/how)    -> 3 sub-questions
    complex (compare, list, advice) -> 4 or 5 sub-questions
- The intent-specific patterns below suggest counts; treat any hint that
  exceeds 5 as capped at 5.
- Each sub-question must explore a DIFFERENT angle. Do not produce
  near-duplicate variants ("Did X lose a job?" + "Did X lose her job?" +
  "Did X lose a job at the bank?" — that's one angle padded out, not three).

Each sub-question MUST:
- Ask ONE specific factual unit (an event, decision, item, date, location).
- Use concrete keywords that LITERALLY appear in stored facts:
    "jobs" / "lost her job" / "fired" / "started business" / "store" /
    "moved" / "bought" / "married" / "performed" / "traveled" / "studied".
- AVOID vague words: "facts", "attributes", "details", "interests",
  "anything", "life events", "experiences".
- Name the speaker directly. NEVER invent a speaker who isn't named in
  the question or in the speaker list above — if unsure, use ["any"].

NAME NORMALIZATION:
- Speaker names in stored facts are: {speaker_a}, {speaker_b}.
- If the question uses a similar-but-different name (e.g. "Alex" for
  "Alexandra", "Jo" for "Joanne", a different spelling, or a nickname),
  normalize to the
  ACTUAL speaker name in the speakers field.
- If you are uncertain which speaker is intended, set speakers=["any"] so
  the retrieval is unfiltered.

Pattern by question type:

  "What do X and Y have in common?"
    Generate 4 or 5 sub-questions covering DIFFERENT life dimensions for
    both speakers. Each sub-question targets ONE specific dimension so it
    keyword-matches the concrete stored fact.
    IMPORTANT — for "in common" questions, the gold answer is almost ALWAYS
    a SHARED CONCRETE EVENT (both lost jobs, both moved cities, both started
    businesses, both attended X). NEVER assume the answer is an abstract
    state ("share a passion", "are pursuing dreams", "have a bond"). The
    sub-questions MUST target CONCRETE EVENTS and TRANSITIONS, not
    abstractions. Each sub-Q should ask about a specific factual unit that
    could be a YES/NO event:
      "Did X lose a job?" "Did Y lose a job?"
      "Did X start a business?" "Did Y start a business?"
      "Did X move to a new city?" "Did Y move?"
    This concrete framing forces recall to surface event-level memories,
    not abstract co-occurrence memories that the reranker would prefer.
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

  "What does X look like?" / "What should X include?" / "What features
  does X have?" / "What is X made of?":
    Multi-attribute questions need DIVERSE FACET sub-Qs — one per likely
    attribute axis. Do NOT just rephrase the head noun. Each sub-Q
    targets a different orthogonal facet so retrieval pulls a varied
    evidence set:
    -> "Where is X located?" / "What environment is X in?"  (location)
    -> "What is X made of?" / "What material is in X?"     (material)
    -> "What lighting does X have?"                         (lighting)
    -> "What equipment is in X?" / "What features does X have?"
    -> "What size is X?" / "How big is X?"
    Adapt the facet sub-Qs to the question's domain (a studio has
    location/lighting/flooring; a meal has ingredients/preparation/
    presentation; a recipe has ingredients/steps/time). Aim for 3-5
    sub-Qs covering different orthogonal facets, not 4 variations of
    the same noun.

  "What makes X a (good/great/perfect/successful/ideal) Y?" /
  "Why is X a good Y?" / "What qualities make X a Y?" /
  "What's special about X (as a Y)?" / "According to Z, what makes X a Y?":
    Target QUALITIES and TRAITS, NOT CV facts (jobs, studies, travel).
    -> "What qualities does X have as a Y?"        (speakers=[any])
    -> "What positive traits does X show?"         (speakers=[any])
    -> "What does Z admire about X?"               (speakers=[Z])  [if Z named]
    -> "How does Z describe X?"                    (speakers=[Z])  [if Z named]
    -> "What does Z say X is good at?"             (speakers=[Z])  [if Z named]
    Do NOT emit sub-Qs about jobs/studies/travel/performances — those
    surface CV facts, not the qualities the question asks about.

  "When did X do Y?"
    -> "When did X do Y?"                   (speakers=[X])

  "Where has X been?" / "What cities/places has X visited?" / "List X's travels":
    Generate 3 to 5 probe sub-questions covering specific candidate places.
    Match common place keywords stored in conversation memories.
    -> "Has X visited Paris?"               (speakers=[X])
    -> "Has X visited Rome?"                (speakers=[X])
    -> "Has X visited New York?"            (speakers=[X])
    -> "What cities has X been to?"         (speakers=[X])
    -> "What countries has X traveled to?"  (speakers=[X])

  "Which events has X participated in?" / "What things has X gone to?"
  / "What gatherings has X attended?":
    LIST-style event questions need BROAD VOCABULARY sub-Qs to maximize
    recall. The memory store may use any of many event synonyms; if your
    sub-Qs only use the question's exact word, recall misses memories
    that used a synonym. Emit at least one sub-Q using a wide
    event-synonym vocabulary:
    -> "Has X been to a fair / expo / show / competition / festival /
       conference / meetup / gathering / exhibition?"  (speakers=[X])
    -> "What conferences has X attended?"                (speakers=[X])
    -> "What competitions / contests has X been in?"     (speakers=[X])
    -> "What fairs or shows has X gone to?"              (speakers=[X])
    -> "What public events has X performed at?"          (speakers=[X])
    The multi-synonym phrasing in the first sub-Q is intentional — it
    increases lexical coverage at the recall step.

  "How long after X did Y happen?" / "When did Y happen relative to X?":
    Generate sub-questions for both anchor events so dates can be compared.
    -> "On what date did X happen?"         (speakers=[subj])
    -> "On what date did Y happen?"         (speakers=[subj])

  "How long [did it take / to / for X to / does it take to] do Y?" (Fix #15):
    Duration questions need BOTH a decision-anchor (when X DECIDED to do Y)
    AND a completion-anchor (when X actually did Y). Without the decision
    anchor, the Generator can only see the end date and miscomputes.
    -> "When did X decide to do Y?"                  (speakers=[X])
    -> "What event triggered X starting Y?"          (speakers=[X])
    -> "When did X complete/finish/open Y?"          (speakers=[X])
    -> "How many months between X's plan and Y?"     (speakers=[X])

  "What advice does X give Y about Z?" / "What did X tell Y about doing Z?" (Fix #15):
    Advice questions often have MULTIPLE distinct advice clusters in memory.
    Generate sub-questions targeting different advice topics to surface
    every cluster, not just the first one recalled.
    -> "What did X tell Y to do for Z?"                       (speakers=[X])
    -> "What relationships did X advise Y to build?"          (speakers=[X])
    -> "What brand/image advice did X give Y?"                (speakers=[X])
    -> "What attitude/mindset did X recommend to Y?"          (speakers=[X])
    -> "What specific actions did X suggest for Z?"           (speakers=[X])

  "What did A and B compare Z to?" / "What metaphor did A and B use for Z?" (Fix #15):
    Shared-metaphor questions need the SHARED comparison, not individual ones.
    Generate sub-Qs to find both individual takes AND the joint comparison.
    -> "What did A say Z is like?"                   (speakers=[A])
    -> "What did B say Z is like?"                   (speakers=[B])
    -> "What metaphor did A and B share for Z?"      (speakers=[any])
    -> "What did A and B agree Z resembles?"         (speakers=[any])

  "How did X promote/advertise/market/sell Y?" (Fix #15):
    Promotion-method questions need SYNONYM expansion — the gold answer
    may include methods that aren't literally called "promotion" (e.g.
    artist collaborations, limited editions, influencer marketing).
    -> "How did X advertise Y?"                      (speakers=[X])
    -> "What marketing did X do for Y?"              (speakers=[X])
    -> "How did X get the word out about Y?"         (speakers=[X])
    -> "What collaborations did X do for Y?"         (speakers=[X])
    -> "What special items/editions did X make for Y?" (speakers=[X])

INTENT CLASSIFICATION (Fix #32) — classify the question into ONE of these labels:

- "list": asks for multiple items in a category.
    Examples: "What X has Y done?", "What activities / desserts / states /
    martial arts / events / causes / friends...", "List all X", any "What X
    [has/does/did]" where X is a plural noun and Y is the subject.
- "duration": asks for an elapsed time between two events.
    Examples: "How long did X take", "How many [months/years/days] between
    X and Y", "From when did X start to when did Y happen".
- "compare": asks for shared / joint state between two parties.
    Examples: "What do A and B have in common", "Compare A and B",
    "Describe A and B together", "What do A and B both do".
- "verbatim": asks for someone's exact words / a direct quote.
    Examples: "What did X say", "What were X's exact words",
    "X's quote on Y".
- "single_fact": everything else — when/where/who/why/which/what (single
    answer). Default for any question not matching the above.

The intent drives downstream routing: single_fact uses a lighter pipeline,
list/duration/compare/verbatim use the full PRISM loop.

Output JSON only:
{{
  "intent": "list|duration|compare|verbatim|single_fact",
  "sub_questions": [
    {{"text": "...", "speakers": ["..."]}}
  ]
}}

Question: {question}
