"""JSON vs YAML reliability experiment on the Analyzer step.

Question under test: "Do LLMs produce less reliable YAML than JSON?"

Design:
    - Load N questions from LoCoMo conv-2.
    - For each Q, call Azure GPT-5.5 TWICE:
        (a) with a JSON-output prompt — no provider structured-output mode,
            so we test the FORMAT, not Azure's json_object guarantee.
        (b) with a YAML-output prompt — same content rules, output shape
            swapped to YAML.
    - Strip ```json / ```yaml code fences (production prism.py does this).
    - Try to parse and validate shape:
        * top-level dict
        * has key ``sub_questions`` (list)
        * each sub-question has ``text`` (str) and ``speakers`` (list[str])
    - Tally per-format: parse_ok / parse_failed_format / shape_invalid.

Usage:
    uv run python examples/yaml_vs_json_analyzer.py --n 50
"""

from __future__ import annotations

import argparse
import json
import random
import re
import time
from typing import Any

import yaml

from memgc.llm.azure_openai import AzureOpenAIClient
from memgc.llm.base import ChatMessage

DATASET = (
    "/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/"
    "datasets/locomo/locomo10.json"
)
SCORED_CATEGORIES = (1, 2, 4)

JSON_PROMPT_TEMPLATE = """Decompose the question into focused sub-questions for memory retrieval.

Each sub-question MUST:
- Ask ONE specific factual unit (an event, decision, item, date, location).
- Name the speaker directly (use ["any"] if uncertain).

Speakers in the conversation: {speaker_a}, {speaker_b}.

Output JSON only (no markdown, no commentary):
{{"sub_questions": [
    {{"text": "...", "speakers": ["..."]}}
]}}

Question: {question}
"""

YAML_PROMPT_TEMPLATE = """Decompose the question into focused sub-questions for memory retrieval.

Each sub-question MUST:
- Ask ONE specific factual unit (an event, decision, item, date, location).
- Name the speaker directly (use ["any"] if uncertain).

Speakers in the conversation: {speaker_a}, {speaker_b}.

Output YAML only (no markdown, no commentary):
sub_questions:
  - text: "..."
    speakers: ["..."]

Question: {question}
"""

CODE_FENCE_RE = re.compile(r"^```(?:json|yaml|yml)?\s*\n?|```\s*$", re.MULTILINE)


def strip_fences(s: str) -> str:
    """Strip ```json / ```yaml code fences if present (matches prism.py behavior)."""
    return CODE_FENCE_RE.sub("", s).strip()


def validate_shape(parsed: Any) -> tuple[bool, str]:
    """Validate parsed dict has the expected analyzer shape.

    Returns (ok, reason).
    """
    if not isinstance(parsed, dict):
        return False, f"top-level not dict: {type(parsed).__name__}"
    if "sub_questions" not in parsed:
        return False, "missing 'sub_questions' key"
    sqs = parsed["sub_questions"]
    if not isinstance(sqs, list):
        return False, f"sub_questions not list: {type(sqs).__name__}"
    for i, sq in enumerate(sqs):
        if not isinstance(sq, dict):
            return False, f"sub_question[{i}] not dict"
        if "text" not in sq or not isinstance(sq["text"], str):
            return False, f"sub_question[{i}].text missing or not str"
        if "speakers" not in sq or not isinstance(sq["speakers"], list):
            return False, f"sub_question[{i}].speakers missing or not list"
    return True, "ok"


def run_one(
    llm: AzureOpenAIClient,
    prompt: str,
    parser: str,
) -> dict[str, Any]:
    """Call LLM once, parse, validate. Returns metrics dict."""
    t0 = time.time()
    try:
        response = llm.chat(
            [ChatMessage(role="user", content=prompt)],
            temperature=0.0,
            max_tokens=2000,
        )
    except Exception as exc:
        return {
            "outcome": "llm_error",
            "reason": str(exc)[:120],
            "latency_s": time.time() - t0,
            "tokens_in": 0,
            "tokens_out": 0,
            "n_subq": 0,
        }
    raw = response.content
    stripped = strip_fences(raw)
    try:
        if parser == "json":
            parsed = json.loads(stripped)
        elif parser == "yaml":
            parsed = yaml.safe_load(stripped)
        else:
            raise ValueError(f"unknown parser: {parser}")
    except (json.JSONDecodeError, yaml.YAMLError) as exc:
        return {
            "outcome": "parse_failed",
            "reason": f"{type(exc).__name__}: {str(exc)[:120]}",
            "latency_s": time.time() - t0,
            "tokens_in": response.input_tokens,
            "tokens_out": response.output_tokens,
            "n_subq": 0,
            "raw": raw[:300],
        }
    ok, reason = validate_shape(parsed)
    n_subq = 0
    if ok:
        n_subq = len(parsed.get("sub_questions", []))
    return {
        "outcome": "ok" if ok else "shape_invalid",
        "reason": reason,
        "latency_s": time.time() - t0,
        "tokens_in": response.input_tokens,
        "tokens_out": response.output_tokens,
        "n_subq": n_subq,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--n", type=int, default=50, help="number of questions")
    parser.add_argument(
        "--conv-index",
        type=int,
        default=None,
        help="Pin to one conv (0-9). Default: pool across all 10 conversations.",
    )
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--verbose", action="store_true")
    args = parser.parse_args()

    print(f"Loading dataset from {DATASET}", flush=True)
    with open(DATASET) as f:
        data = json.load(f)

    pool: list[tuple[dict[str, Any], str, str]] = []
    if args.conv_index is not None:
        conv = data[args.conv_index]
        a = conv["conversation"]["speaker_a"]
        b = conv["conversation"]["speaker_b"]
        pool.extend(
            (qa, a, b)
            for qa in conv["qa"]
            if qa["category"] in SCORED_CATEGORIES
        )
        scope = f"conv-{args.conv_index} ({a} & {b})"
    else:
        for conv in data:
            a = conv["conversation"]["speaker_a"]
            b = conv["conversation"]["speaker_b"]
            pool.extend(
                (qa, a, b)
                for qa in conv["qa"]
                if qa["category"] in SCORED_CATEGORIES
            )
        scope = f"all {len(data)} convs (pool of {len(pool)} scored Qs)"

    rng = random.Random(args.seed)
    sample = rng.sample(pool, k=min(args.n, len(pool)))
    print(f"Sampled {len(sample)} questions from {scope}", flush=True)

    llm = AzureOpenAIClient.from_env()

    json_outcomes: list[dict[str, Any]] = []
    yaml_outcomes: list[dict[str, Any]] = []

    for i, (qa, sa, sb) in enumerate(sample, 1):
        q = qa["question"]
        cat = qa["category"]
        if args.verbose:
            print(f"\n[{i}/{len(sample)}] cat={cat}  Q: {q[:80]!r}", flush=True)

        json_prompt = JSON_PROMPT_TEMPLATE.format(
            speaker_a=sa, speaker_b=sb, question=q
        )
        yaml_prompt = YAML_PROMPT_TEMPLATE.format(
            speaker_a=sa, speaker_b=sb, question=q
        )

        jr = run_one(llm, json_prompt, parser="json")
        yr = run_one(llm, yaml_prompt, parser="yaml")
        json_outcomes.append(jr)
        yaml_outcomes.append(yr)

        if args.verbose:
            jr_reason = jr.get("reason", "")[:60]
            yr_reason = yr.get("reason", "")[:60]
            print(
                f"   JSON: {jr['outcome']:<14} t={jr['latency_s']:.1f}s "
                f"subq={jr['n_subq']}  {jr_reason}",
                flush=True,
            )
            print(
                f"   YAML: {yr['outcome']:<14} t={yr['latency_s']:.1f}s "
                f"subq={yr['n_subq']}  {yr_reason}",
                flush=True,
            )
        else:
            j_ok = "ok" if jr["outcome"] == "ok" else "FAIL"
            y_ok = "ok" if yr["outcome"] == "ok" else "FAIL"
            print(
                f"[{i:2d}/{len(sample)}] JSON {j_ok:<4}  YAML {y_ok:<4}  "
                f"({jr['latency_s']:.0f}s / {yr['latency_s']:.0f}s)",
                flush=True,
            )

    def summarize(name: str, outcomes: list[dict[str, Any]]) -> None:
        n = len(outcomes)
        ok = sum(1 for o in outcomes if o["outcome"] == "ok")
        parse_fail = sum(1 for o in outcomes if o["outcome"] == "parse_failed")
        shape_bad = sum(1 for o in outcomes if o["outcome"] == "shape_invalid")
        llm_err = sum(1 for o in outcomes if o["outcome"] == "llm_error")
        tot_lat = sum(o["latency_s"] for o in outcomes)
        tot_in = sum(o["tokens_in"] for o in outcomes)
        tot_out = sum(o["tokens_out"] for o in outcomes)
        n_subq = sum(o["n_subq"] for o in outcomes if o["outcome"] == "ok")
        print(f"  {name}:", flush=True)
        print(f"    ok               : {ok}/{n} ({100*ok/n:.1f}%)", flush=True)
        print(f"    parse_failed     : {parse_fail}/{n} ({100*parse_fail/n:.1f}%)", flush=True)
        print(f"    shape_invalid    : {shape_bad}/{n} ({100*shape_bad/n:.1f}%)", flush=True)
        print(f"    llm_error        : {llm_err}/{n}", flush=True)
        print(f"    avg latency      : {tot_lat/n:.1f}s", flush=True)
        print(f"    total tokens in  : {tot_in}", flush=True)
        print(f"    total tokens out : {tot_out}", flush=True)
        if ok > 0:
            print(f"    avg sub-Qs/parse : {n_subq/ok:.1f}", flush=True)

    print("\n=== RESULTS ===", flush=True)
    summarize("JSON", json_outcomes)
    summarize("YAML", yaml_outcomes)

    # Show failure examples for the loser, if any
    for label, outcomes in [("JSON", json_outcomes), ("YAML", yaml_outcomes)]:
        bad = [o for o in outcomes if o["outcome"] in ("parse_failed", "shape_invalid")]
        if not bad:
            continue
        print(f"\n--- {label} failure samples (up to 3) ---", flush=True)
        for o in bad[:3]:
            print(f"  outcome={o['outcome']}  reason={o.get('reason','?')}", flush=True)
            if "raw" in o:
                print(f"  raw: {o['raw']!r}", flush=True)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
