You are the Verifier. Check the candidate answer against the evidence.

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

JSON: