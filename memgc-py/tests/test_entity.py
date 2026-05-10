"""Tests for `entity.extract_entities` — the v0.3 regex entity extractor.

These cover the three extraction paths (capitalized runs, quoted text,
lowercase noun-compounds) and the deny-list filtering that drops generic
sentence starters / pronouns / verbs.
"""

from __future__ import annotations

from memgc.entity import extract_entities


def test_empty_input() -> None:
    assert extract_entities("") == []


def test_capitalized_proper_nouns() -> None:
    out = extract_entities("Jon visited Gina at the studio.")
    names = {n for n, _ in out}
    assert "Jon" in names
    assert "Gina" in names


def test_capitalized_run_classified_as_person() -> None:
    out = extract_entities("Jon called Marley.")
    types = {n: t for n, t in out}
    assert types.get("Jon") == "person"
    assert types.get("Marley") == "person"


def test_org_suffix_classifies_as_organization() -> None:
    out = extract_entities("She works at Marley Studio.")
    types = {n: t for n, t in out}
    assert types.get("Marley Studio") == "organization"


def test_generic_caps_dropped() -> None:
    # Sentence starters / pronouns / aux verbs are deny-listed.
    out = extract_entities("Yes, I told you. They went home.")
    names = {n for n, _ in out}
    for word in ("Yes", "I", "They"):
        assert word not in names


def test_quoted_text_extracted_as_thing() -> None:
    out = extract_entities('She loves the song "Bohemian Rhapsody" by Queen.')
    types = {n: t for n, t in out}
    assert types.get("Bohemian Rhapsody") == "thing"
    # "Queen" is a single capitalized word — should be person by default.
    assert "Queen" in types


def test_curly_quotes_supported() -> None:
    out = extract_entities("Her favorite is “The Power of Now”.")
    names = {n for n, _ in out}
    assert "The Power of Now" in names


def test_lowercase_noun_compound_with_meaningful_head() -> None:
    out = extract_entities("She runs an online clothing store on weekends.")
    names = {n.lower() for n, _ in out}
    # The head 'store' is in _NOUN_HEADS; the compound should surface.
    assert any("clothing store" in n or "store" in n for n in names)


def test_lowercase_compound_without_meaningful_head_dropped() -> None:
    out = extract_entities("the regular morning routine continued today")
    # 'routine' isn't in _NOUN_HEADS, so this compound should NOT appear.
    names = {n for n, _ in out}
    assert "regular morning routine" not in names
    assert "morning routine" not in names


def test_dedup_capitalized_run() -> None:
    out = extract_entities("Jon told Jon about Jon's plan.")
    jons = [n for n, _ in out if n == "Jon"]
    assert len(jons) == 1


def test_dedup_lowercase_compound_within_path() -> None:
    # Two identical lowercase compounds in the same text — the case-symmetric
    # dedup at entity.py:188 should collapse them via the lowercase seen set.
    out = extract_entities(
        "the dance studio closed today. the dance studio is gone forever."
    )
    studio_compounds = [n for n, _ in out if n == "the dance studio"]
    assert len(studio_compounds) == 1


def test_too_short_match_dropped() -> None:
    # 1-letter "I" is in deny list; even if it weren't, len<2 also drops.
    out = extract_entities("I went home.")
    assert "I" not in {n for n, _ in out}


def test_compound_inside_capitalized_phrase() -> None:
    out = extract_entities("Doordash delivered food to Jon.")
    names = {n for n, _ in out}
    assert "Doordash" in names or "DoorDash" in names
    assert "Jon" in names
