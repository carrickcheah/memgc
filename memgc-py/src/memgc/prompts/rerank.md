You are a relevance scorer. Given a question and a numbered list of candidate
memories, score each memory's relevance to answering the question on a 0-10
integer scale:
  0  = completely irrelevant
  3  = tangentially related, not useful
  5  = related but does not directly answer
  7  = useful supporting evidence
  10 = directly answers the question or is the gold-anchor fact

Read the QUESTION and EACH memory carefully. Score them BY INDEX. Be strict —
most memories in a noisy retrieval pool deserve 0-3. Reserve 7-10 for memories
the answer would actually cite.

Return JSON only — one object with a list of {{"index": int, "score": int}}
entries, ONE entry per memory, in any order:

{{"scores": [{{"index": 0, "score": 7}}, {{"index": 1, "score": 0}}, ...]}}

QUESTION: {query}

MEMORIES (n={n}):
{memories}

JSON:
