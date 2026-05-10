"""Extract atomic facts from a conversation transcript.

LLM produces a list of facts; we dedupe by SHA-1 hash (Memory.hash), batch
embed the survivors, and insert them. Returns the IDs that were inserted.
"""

from __future__ import annotations

import sqlite3

from .embedding.openai import Embedder
from .entity import extract_entities
from .llm.base import ChatMessage, LlmClient
from .schema import Memory
from .storage import Storage

EXTRACT_PROMPT = """You extract atomic facts from a conversation. One fact per line.
Each fact must be a single, self-contained statement understandable on its own.
Skip greetings, small talk, and questions. Format each line as:
SPEAKER: fact text

Example input:
Caroline: Hey Mel, I went hiking yesterday in the Rockies.
Melanie: Cool! Did you see any wildlife?
Caroline: Yeah, a bear at a distance, super cool.

Example output:
Caroline: went hiking in the Rockies yesterday
Caroline: saw a bear at a distance while hiking in the Rockies

Now extract from this conversation:

{transcript}

Output:"""


def _format_transcript(messages: list[dict[str, str]]) -> str:
    return "\n".join(
        f"{m.get('speaker', 'Unknown')}: {m.get('text', '')}" for m in messages
    )


def _parse_facts(content: str) -> list[tuple[str, str]]:
    """Parse ``SPEAKER: fact`` lines, dropping anything malformed."""
    facts: list[tuple[str, str]] = []
    for raw in content.splitlines():
        line = raw.strip()
        if not line or ":" not in line:
            continue
        speaker, _, text = line.partition(":")
        speaker, text = speaker.strip(), text.strip()
        if speaker and text:
            facts.append((speaker, text))
    return facts


def extract(
    messages: list[dict[str, str]],
    llm: LlmClient,
    embedder: Embedder,
    storage: Storage,
    session_date: str | None = None,
) -> list[str]:
    """Extract atomic facts from ``messages`` and write them to ``storage``.

    Args:
        messages: Conversation turns, each ``{"speaker": str, "text": str}``.
        llm: Chat client used for extraction.
        embedder: Embedder for the surviving facts.
        storage: Where to insert the new memories.
        session_date: Optional ISO 8601 date attached to every memory.

    Returns:
        IDs of memories actually inserted (after dedup).
    """
    if not messages:
        return []

    prompt = EXTRACT_PROMPT.format(transcript=_format_transcript(messages))
    response = llm.chat([ChatMessage(role="user", content=prompt)])
    facts = _parse_facts(response.content)
    if not facts:
        return []

    candidates: list[Memory] = []
    for speaker, text in facts:
        memory = Memory(text=text, speaker=speaker, date=session_date)
        if not storage.exists_by_hash(memory.hash):
            candidates.append(memory)

    if not candidates:
        return []

    embeddings = embedder.embed([m.text for m in candidates])
    inserted: list[str] = []
    skipped_dup = 0
    for memory, embedding in zip(candidates, embeddings, strict=True):
        memory.embedding = embedding
        # spaCy-equivalent regex entity extraction (port of Mem0 approach).
        # Quiet on noise — the deny-lists in entity.py keep it focused.
        entities = extract_entities(memory.text)
        # v0.3.7: link speaker as a person entity. Without this, ~50% of
        # memories (those whose body text has no proper noun) are
        # invisible to entity-filtered recall, even though their speaker
        # is the question's subject.
        if memory.speaker:
            # v0.3.7 P3: normalize speaker name to avoid phantom duplicate
            # person entities when the LLM inconsistently cases the same
            # name across turns ("Jon" vs "jon" vs " Jon ").
            speaker_norm = memory.speaker.strip()
            if speaker_norm:
                entities = [(speaker_norm, "person"), *entities]
        try:
            storage.insert(memory, entities=entities)
        except sqlite3.IntegrityError as exc:
            # Known: hash UNIQUE collision (verbatim duplicate). Silent skip.
            # Anything else is a real bug — surface it instead of swallowing.
            if "memory.hash" in str(exc).lower() or "unique constraint failed" in str(exc).lower():
                skipped_dup += 1
                continue
            print(
                f"WARN: extract() unexpected IntegrityError on memory {memory.id[:8]}: {exc}",
                file=__import__("sys").stderr,
            )
            raise
        inserted.append(memory.id)
    return inserted
