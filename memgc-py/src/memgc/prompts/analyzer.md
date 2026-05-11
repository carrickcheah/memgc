Decompose the question into focused sub-questions for memory retrieval.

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
