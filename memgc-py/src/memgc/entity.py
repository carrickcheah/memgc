"""Entity extraction for memgc — stdlib-only port of Mem0's approach.

Adapted from ``mem0/utils/entity_extraction.py``. Mem0 uses spaCy NLP for
proper-noun + noun-compound detection. We mirror the *spirit* (capitalized
multi-word sequences, quoted text, deny-list filtering) using only the
standard library, so we can run on Python 3.14 (where spaCy wheels do not
exist yet) and avoid the ~500 MB spaCy model download.

Public API:
    extract_entities(text: str) -> list[tuple[str, str]]
        Returns a list of (name, type) tuples. Type is one of:
          "person"       — capitalized name candidates
          "organization" — capitalized multi-word phrases that include a
                           generic suffix like "studio" / "store" / "inc"
          "thing"        — quoted text or other noun phrases
        Mem0 uses similar coarse types; we keep them coarse for retrieval
        purposes (the filter only matches names, not types).

When spaCy gains Python 3.14 support, we can swap the regex internals for
the original spaCy doc walk and keep the same public API.
"""

from __future__ import annotations

import re

# --- Mem0-derived deny lists --------------------------------------------------

# Words that are too generic to be useful as entity heads.
_GENERIC_HEADS: frozenset[str] = frozenset(
    {
        "thing", "stuff", "way", "time", "experience", "situation", "case",
        "fact", "matter", "issue", "idea", "thought", "feeling", "place",
        "area", "part", "kind", "type", "sort", "lot", "bit", "day", "year",
        "week", "month", "moment", "instance", "example", "technique",
        "method", "approach", "process", "step", "tool", "result", "outcome",
        "goal", "task", "item", "topic", "scale", "size", "level", "degree",
        "amount", "number", "style", "look", "color", "colour", "shape",
        "form", "piece", "section", "side", "end", "edge", "surface", "point",
        "they", "them", "this", "that", "these", "those",
    }
)

# Capitalized single words that are too generic to be proper nouns
# (often appear capitalized at sentence start or in markdown).
_GENERIC_CAPS: frozenset[str] = frozenset(
    {
        "Works", "Items", "Things", "Stuff", "Resources", "Options", "Tips",
        "Ideas", "Steps", "Ways", "Methods", "Tools", "Features", "Benefits",
        "Examples", "Details", "Notes", "Instructions", "Guidelines",
        "Recommendations", "Suggestions", "Overview", "Summary", "Conclusion",
        "Introduction", "Pros", "Cons", "Advantages", "Disadvantages",
        # Sentence-starter pronouns and modal/aux verbs that get mistakenly
        # extracted because they show up capitalized at the start of a memory.
        "Yes", "No", "I", "We", "They", "He", "She", "It", "You", "Both",
        "The", "A", "An", "And", "Or", "But", "Of", "In", "On", "At",
        "From", "To", "For", "With", "By", "After", "Before", "When",
        "Where", "What", "Why", "How", "Who", "Which", "If", "Then",
        "Has", "Have", "Had", "Will", "Would", "Could", "Should",
        "Was", "Were", "Is", "Are", "Be", "Been", "Being",
        "Do", "Does", "Did", "Done",
        "Can", "May", "Might", "Must", "Shall",
        "Says", "Said", "Tells", "Told",
        "Thinks", "Thought", "Believes", "Believed",
        "Wants", "Wanted", "Likes", "Liked", "Loves", "Loved",
    }
)

# Domain-suffix words that signal an organization/business when they
# appear as the tail of a capitalized phrase.
_ORG_SUFFIXES: frozenset[str] = frozenset(
    {
        "Inc", "LLC", "Ltd", "Corp", "Co", "Company", "Group",
        "Studio", "Store", "Shop", "Bar", "Cafe", "Restaurant",
        "School", "University", "College", "Institute",
        "Lab", "Labs", "Office", "Hospital", "Foundation",
    }
)

# Quoted-text pattern (single or double quotes, including curly quotes).
_QUOTED = re.compile(
    r"\"([^\"\n]{2,80})\"|'([^'\n]{2,80})'|“([^”\n]{2,80})”",
)

# Capitalized run: "Jon", "Gina", "Marley Flooring", "DoorDash" (camelCase
# inside a single token also counts).
_CAPITALIZED_RUN = re.compile(
    r"\b(?:[A-Z][a-z0-9]+(?:[A-Z][a-z0-9]+)*)(?:\s+(?:of\s+|the\s+|de\s+)?"
    r"[A-Z][a-z0-9]+(?:[A-Z][a-z0-9]+)*){0,3}\b"
)

# Lowercase noun-compound heuristic: a sequence of 2-3 lowercase words
# where the head is a meaningful noun and we're not blocked by deny list.
# Used for things like "online clothing store" / "dance competition".
_LOWER_COMPOUND = re.compile(
    r"\b([a-z]{3,15}(?:[ -][a-z]{3,15}){1,2})\b"
)

# Heads that signal a memorable noun-compound (e.g. "store", "studio").
_NOUN_HEADS: frozenset[str] = frozenset(
    {
        "store", "stores", "studio", "studios", "shop", "shops",
        "school", "schools", "office", "offices", "company", "companies",
        "competition", "competitions", "contest", "contests",
        "festival", "festivals", "fair", "fairs", "event", "events",
        "campaign", "campaigns", "exhibition", "exhibitions",
        "conference", "conferences", "show", "shows", "venue", "venues",
        "gallery", "galleries", "market", "markets",
        "club", "clubs", "team", "teams", "league", "leagues",
        "course", "courses", "class", "classes", "workshop", "workshops",
        "session", "sessions", "trip", "trips", "tour", "tours",
        "movie", "movies", "song", "songs", "book", "books", "album",
        "city", "cities", "country", "countries", "town", "towns",
        "park", "parks", "beach", "beaches", "hotel", "hotels",
        "job", "jobs", "career", "careers", "business", "businesses",
        "product", "products", "brand", "brands",
    }
)

# Fix #4: Domain vocabulary of single-token style nouns (dance / music /
# fashion). These are too generic for capitalized-proper-noun extraction
# yet too important to drop, because LoCoMo Qs ask things like "What is
# Gina's favorite style of dance?" with gold answer "Contemporary" — the
# memory text reads "performed a contemporary piece". Without a
# Contemporary entity row, no Gina↔Contemporary edge exists, the
# entity filter never bridges the lexical gap, and answer() returns
# "Not Answerable". Matching is case-insensitive on a single isolated
# token; spans that overlap with an already-captured entity (capitalized
# run, quoted text, or lowercase compound) are skipped to avoid
# double-counting "contemporary" inside "contemporary piece".
_STYLE_TERMS: frozenset[str] = frozenset(
    {
        # dance
        "contemporary", "ballet", "tap", "hip-hop", "hiphop", "jazz",
        "modern", "salsa", "swing", "breakdance", "ballroom", "bachata",
        "tango", "waltz", "flamenco", "lyrical",
        # music
        "rock", "pop", "classical", "country", "blues", "folk", "techno",
        "house", "reggae", "indie", "metal", "punk", "soul",
        "funk", "disco", "ambient", "edm",
        # fashion / aesthetic
        "vintage", "bohemian", "minimalist", "formal", "casual",
        "streetwear", "athleisure", "preppy", "grunge", "goth",
        "retro", "edgy", "chic", "sporty",
    }
)

# Standalone single-token regex — captures one alphabetic word (with an
# optional internal hyphen for "hip-hop") flanked by word boundaries. Used
# only as a coarse pre-filter; the membership check against
# ``_STYLE_TERMS`` is what actually decides whether the token is kept.
_SINGLE_TOKEN = re.compile(r"\b([A-Za-z]+(?:-[A-Za-z]+)?)\b")


def _classify(name: str) -> str:
    """Coarse type for an entity name (Mem0-equivalent buckets)."""
    parts = name.split()
    if any(p in _ORG_SUFFIXES for p in parts):
        return "organization"
    if len(parts) == 1 and name[0].isupper() and name.isalpha():
        return "person"
    return "thing"


def _is_useful_head(token_lower: str) -> bool:
    """Reject deny-listed generic heads."""
    return token_lower not in _GENERIC_HEADS


def extract_entities(text: str) -> list[tuple[str, str]]:
    """Return a list of (entity_name, entity_type) found in ``text``.

    Drops generic single capitalized words (sentence starters), deny-listed
    generic heads, and very short matches. Output names are not lowercased
    or stemmed — they are stored as-seen so retrieval can match both
    capitalized and partial substring queries downstream.
    """
    if not text:
        return []

    seen: set[str] = set()
    results: list[tuple[str, str]] = []
    # Fix #4: track character spans of every accepted match so the
    # style-term pass (4) can skip standalone tokens that already live
    # inside a larger captured compound (e.g. "contemporary piece").
    covered: list[tuple[int, int]] = []

    # 1) Capitalized runs (proper nouns and orgs).
    for match in _CAPITALIZED_RUN.finditer(text):
        candidate = match.group(0).strip()
        if not candidate:
            continue
        # Single-word: drop if it's in the generic-caps deny list.
        if " " not in candidate and candidate in _GENERIC_CAPS:
            continue
        if len(candidate) < 2:
            continue
        if candidate in seen:
            continue
        seen.add(candidate)
        results.append((candidate, _classify(candidate)))
        covered.append((match.start(), match.end()))

    # 2) Quoted text — songs, titles, special terms.
    for match in _QUOTED.finditer(text):
        for grp in match.groups():
            if grp:
                candidate = grp.strip()
                if 2 <= len(candidate) <= 80 and candidate not in seen:
                    seen.add(candidate)
                    results.append((candidate, "thing"))
                    covered.append((match.start(), match.end()))

    # 3) Lowercase noun compounds with a meaningful head
    #    (catches "online clothing store", "dance competition", etc).
    for match in _LOWER_COMPOUND.finditer(text):
        candidate = match.group(0).strip()
        head = candidate.split()[-1].lower()
        if head not in _NOUN_HEADS:
            continue
        if not _is_useful_head(head):
            continue
        # v0.3.7 P3: dedup case-symmetrically (always lowercase the key).
        if candidate.lower() in seen:
            continue
        seen.add(candidate.lower())
        results.append((candidate, "thing"))
        covered.append((match.start(), match.end()))

    # 4) Fix #4: standalone style-vocab tokens (dance / music / fashion).
    #    Match single alphabetic words (with optional internal hyphen for
    #    "hip-hop"); accept only if the lowercased form is in
    #    ``_STYLE_TERMS`` and the span does NOT overlap an already-accepted
    #    capture from passes 1-3. Stored as ``(name, "thing")`` so the
    #    classify() bucket doesn't drift to "person" for capitalized
    #    style words like "Contemporary".
    for match in _SINGLE_TOKEN.finditer(text):
        candidate = match.group(0)
        if candidate.lower() not in _STYLE_TERMS:
            continue
        start, end = match.start(), match.end()
        if any(cs <= start and end <= ce for cs, ce in covered):
            continue
        key = candidate.lower()
        if key in seen:
            continue
        seen.add(key)
        results.append((candidate, "thing"))
        covered.append((start, end))

    return results
