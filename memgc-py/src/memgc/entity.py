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


def _classify(name: str) -> str:
    """Coarse type for an entity name (Mem0-equivalent buckets).

    The quoted-text branch was here historically but is dead: quoted
    matches arrive at this function with delimiters already stripped by
    the regex group capture in extract_entities step 2.
    """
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

    # 2) Quoted text — songs, titles, special terms.
    for match in _QUOTED.finditer(text):
        for grp in match.groups():
            if grp:
                candidate = grp.strip()
                if 2 <= len(candidate) <= 80 and candidate not in seen:
                    seen.add(candidate)
                    results.append((candidate, "thing"))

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

    return results
