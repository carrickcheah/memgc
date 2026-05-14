"""Prompt registry for memgc — every LLM prompt lives as a ``.md`` file
alongside this module.

Why files instead of Python string literals:
  - Diffs read as prose, not escaped-string churn (``\\"`` vanishes).
  - Non-engineers can iterate on prompts without touching ``.py`` files.
  - Each prompt has a single canonical home (``<name>.md``), independent
    of which Python module consumes it.

PRISM has 5 prompts (Analyzer, Selector, Adder, Answer, Verifier). The
extract and consolidate primitives add 2 more for 7 total.

Adapted from the PRISM paper (arxiv 2510.14278), Appendix B, with three
memgc-specific adjustments:
  1. Memory metadata (speaker, date) is exposed to Selector/Adder so they
     can use it as a signal beyond bare passage text.
  2. Analyzer emits ``speakers`` per sub-question, which PrismAgent uses
     for filtered retrieval.
  3. Selector and Generator are tightened against LoCoMo failure modes
     (kept-too-many-distractors and abstract-feeling answers).
"""

from __future__ import annotations

from pathlib import Path

_DIR = Path(__file__).parent


def load_prompt(name: str) -> str:
    """Read ``<name>.md`` from this package's directory.

    Args:
        name: Prompt name without extension (e.g. ``"analyzer"``).

    Returns:
        Raw UTF-8 file contents, ready for ``.format(...)``.

    Raises:
        FileNotFoundError: if ``<name>.md`` does not exist.
    """
    return (_DIR / f"{name}.md").read_text(encoding="utf-8")


ANALYZER_PROMPT = load_prompt("analyzer")
SELECTOR_PROMPT = load_prompt("selector")
ADDER_PROMPT = load_prompt("adder")
ANSWER_PROMPT = load_prompt("answer")
VERIFIER_PROMPT = load_prompt("verifier")
EXTRACT_PROMPT = load_prompt("extract")
CONSOLIDATE_PROMPT = load_prompt("consolidate")
RERANK_PROMPT = load_prompt("rerank")

__all__ = [
    "ADDER_PROMPT",
    "ANALYZER_PROMPT",
    "ANSWER_PROMPT",
    "CONSOLIDATE_PROMPT",
    "EXTRACT_PROMPT",
    "RERANK_PROMPT",
    "SELECTOR_PROMPT",
    "VERIFIER_PROMPT",
    "load_prompt",
]
