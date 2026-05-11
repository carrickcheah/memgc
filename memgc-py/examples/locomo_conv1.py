"""LoCoMo conv-1 benchmark for memgc-py PRISM.

Loads the LoCoMo dataset, ingests conv-1 via mc.extract() per session,
then runs the 81 non-adversarial questions through mc.answer() (PRISM)
and grades each with a strict LLM judge.

Output streams to stdout — pipe through tee for the live single-pane view:

    cd memgc-py
    uv run python examples/locomo_conv1.py 2>&1 | tee /tmp/memgc-py-locomo1.log

Watch live from another shell:

    tail -f /tmp/memgc-py-locomo1.log

Flags:
    --limit N       Only run the first N questions (smoke test).
    --skip-ingest   Reuse the existing DB (default removes & re-ingests).
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from collections import defaultdict
from datetime import datetime
from pathlib import Path
from statistics import median
from typing import Any

from memgc import MemGC
from memgc.llm.azure_openai import AzureOpenAIClient
from memgc.llm.base import ChatMessage, ChatResponse, LlmClient

DATASET = (
    "/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/"
    "datasets/locomo/locomo10.json"
)

# Bold yellow for the per-Q completion line so it stands out when tailing the log.
_YELLOW = "\033[1;33m"
_RESET = "\033[0m"
DB_PATH = "/tmp/memgc-py-locomo1.db"
CONV_INDEX = 1

CATEGORY_NAME = {
    1: "multi-hop",
    2: "temporal",
    3: "open-domain",
    4: "single-hop",
    5: "adversarial",
}
NAME_TO_CODE = {v: k for k, v in CATEGORY_NAME.items()}
SCORED_CATEGORIES = (1, 2, 4)  # exclude open-domain (3) and adversarial (5)

# Q-id presets for fast iteration. Indices are 1-based across the SCORED set
# (matches the bench's per-Q output line, e.g. "[Q40/81]"). Update when new
# bench logs reveal additional weak spots; today these come from
# docs/logs/conv1-full-2026-05-10-60of81.md and 59of81-snippet-probe.md.
WRONG_SINGLEHOP_QIDS: tuple[int, ...] = (
    40, 41, 44, 45, 49, 53, 57, 58, 61, 63, 68, 69, 74, 75, 76, 78, 79, 80,
)
PRESETS: dict[str, tuple[int, ...]] = {
    "wrong-singlehop": WRONG_SINGLEHOP_QIDS,
}

JUDGE_PROMPT = """You are an LLM judge for QA. Decide if the prediction correctly
answers the question, given the gold reference.

ACCEPT (CORRECT) when the prediction:
- Captures the key fact, entity, or event in the gold (paraphrases OK).
- Adds extra context or specificity but the gold's meaning is preserved
  (e.g. "Yes, both X did Y" for gold "Yes" -> CORRECT).
- Drops minor details but the main point matches
  (e.g. "by the water with Marley flooring" for gold "by the water, with natural
  light and Marley flooring" -> CORRECT, captures water + Marley).
- Lists items in a different order (e.g. "Rome, Paris" for "Paris, Rome" -> CORRECT).
- Uses different specificity but the answer is broadly correct
  (e.g. "dance classes" for "one-on-one mentoring" -> CORRECT, both teach dance).
- Yes/No questions: accept "Yes, ..." or "No, ..." with explanation.

REJECT (WRONG) when the prediction:
- States a wrong fact (e.g. "by ads" for gold "worked with artist").
- Says "Not Answerable" when gold has a clear answer.
- Misses the key entity entirely.
- Yes/No questions: gives the OPPOSITE answer (Yes when gold is No).

Question: {question}
Gold answer: {gold}
Predicted answer: {predicted}

Output exactly one word: CORRECT or WRONG. No other text."""


def parse_session_date(s: str) -> str | None:
    """Parse '4:04 pm on 20 January, 2023' → '2023-01-20'."""
    try:
        _, _, date_part = s.partition(" on ")
        return datetime.strptime(date_part.replace(",", "").strip(), "%d %B %Y").strftime(
            "%Y-%m-%d"
        )
    except (ValueError, AttributeError):
        return None


class TokenTracker:
    """LlmClient wrapper that accumulates token usage."""

    def __init__(self, inner: LlmClient) -> None:
        self._inner = inner
        self.input_tokens = 0
        self.output_tokens = 0
        self.calls = 0

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: Any = None,
    ) -> ChatResponse:
        response = self._inner.chat(
            messages,
            temperature=temperature,
            max_tokens=max_tokens,
            response_format=response_format,
            stream_cb=stream_cb,
        )
        self.input_tokens += response.input_tokens
        self.output_tokens += response.output_tokens
        self.calls += 1
        return response


def _gold_to_str(gold: Any) -> str:
    if isinstance(gold, list):
        return " | ".join(str(g) for g in gold)
    return str(gold)


def strict_judge(question: str, gold: Any, predicted: str, llm: LlmClient) -> bool:
    prompt = JUDGE_PROMPT.format(
        question=question, gold=_gold_to_str(gold), predicted=predicted
    )
    response = llm.chat([ChatMessage(role="user", content=prompt)])
    verdict: str = response.content.strip().upper()
    return verdict.startswith("CORRECT")


def _percentile(values: list[float], p: float) -> float:
    if not values:
        return 0.0
    sorted_v = sorted(values)
    idx = min(int(len(sorted_v) * p), len(sorted_v) - 1)
    return sorted_v[idx]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--limit", type=int, default=None)
    parser.add_argument("--skip-ingest", action="store_true")
    parser.add_argument(
        "--db-path",
        type=str,
        default=DB_PATH,
        help="Override the SQLite path (default: /tmp/memgc-py-locomo1.db). "
        "Use a separate path to run a parallel bench against a copied DB.",
    )
    parser.add_argument(
        "--category",
        choices=["multi-hop", "temporal", "single-hop", "all"],
        default="all",
        help="Restrict to one category (default: all scored categories).",
    )
    parser.add_argument(
        "--quiet",
        action="store_true",
        help="Suppress per-step PRISM trace (default: verbose, prints "
        "analyzer/selector/adder/generator/verifier steps to stderr).",
    )
    parser.add_argument(
        "--trace-dir",
        type=str,
        default=None,
        help="Dump full per-Q JSON trace to this directory (one file per Q).",
    )
    parser.add_argument(
        "--qids",
        type=str,
        default=None,
        help="Comma-separated Q indices (1-based) to run, e.g. '40,41,44,45'.",
    )
    parser.add_argument(
        "--preset",
        choices=tuple(PRESETS),
        default=None,
        help=(
            "Run a named subset of Q-ids. 'wrong-singlehop' = the 18 single-hop "
            "questions wrong in past bench runs (Q40,41,44,45,49,53,57,58,61,"
            "63,68,69,74,75,76,78,79,80). Mutually exclusive with --qids."
        ),
    )
    args = parser.parse_args()
    if args.preset and args.qids:
        parser.error("--preset and --qids are mutually exclusive")
    trace_dir = Path(args.trace_dir) if args.trace_dir else None
    if trace_dir:
        trace_dir.mkdir(parents=True, exist_ok=True)
    if args.preset:
        qid_filter: set[int] | None = set(PRESETS[args.preset])
    elif args.qids:
        qid_filter = {int(x) for x in args.qids.split(",")}
    else:
        qid_filter = None

    with open(DATASET) as f:
        data = json.load(f)
    conv = data[CONV_INDEX]
    speaker_a = conv["conversation"]["speaker_a"]
    speaker_b = conv["conversation"]["speaker_b"]

    db_path = Path(args.db_path)
    if not args.skip_ingest:
        db_path.unlink(missing_ok=True)

    # v0.3.7 P5: judge tokens were uncounted, breaking apples-to-apples
    # cost comparisons vs Mem0/MemMachine. Wrap judge in its own tracker.
    judge_llm = TokenTracker(AzureOpenAIClient.from_env())
    bench_llm = TokenTracker(AzureOpenAIClient.from_env())  # tracked for per-Q metrics
    mc = MemGC.open(db_path, llm=bench_llm)

    # 1. INGEST
    if not args.skip_ingest:
        print(f"=== Ingesting conv-{CONV_INDEX} ({speaker_a} & {speaker_b}) ===", flush=True)
        session_keys = sorted(
            (
                k
                for k in conv["conversation"]
                if k.startswith("session_") and not k.endswith("_date_time")
            ),
            key=lambda k: int(k.split("_")[1]),
        )
        t_ingest = time.time()
        total_facts = 0
        for sk in session_keys:
            date_str = conv["conversation"].get(f"{sk}_date_time", "")
            date_iso = parse_session_date(date_str)
            messages = [
                {"speaker": m["speaker"], "text": m["text"]}
                for m in conv["conversation"][sk]
            ]
            ids = mc.extract(messages, session_date=date_iso)
            total_facts += len(ids)
            print(
                f"  {sk:12s}: extracted {len(ids):3d} facts (date={date_iso})",
                flush=True,
            )
        ingest_in = bench_llm.input_tokens
        ingest_out = bench_llm.output_tokens
        print(
            f"=== Ingest done: {total_facts} facts in {time.time() - t_ingest:.1f}s "
            f"(tokens: in={ingest_in:,} out={ingest_out:,}) ===\n",
            flush=True,
        )
    else:
        print(f"=== Skipping ingest, using existing DB at {db_path} ===\n", flush=True)
        ingest_in = ingest_out = 0

    # 2. RUN QUESTIONS
    wanted = (
        set(SCORED_CATEGORIES) if args.category == "all" else {NAME_TO_CODE[args.category]}
    )
    all_filtered = [qa for qa in conv["qa"] if qa["category"] in wanted]
    # Q-id filter (1-based across the SCORED set, matching previous bench output).
    if qid_filter is not None:
        questions = [qa for i, qa in enumerate(all_filtered, 1) if i in qid_filter]
    else:
        questions = all_filtered
    if args.limit:
        questions = questions[: args.limit]

    n_total = len(questions)
    print(f"=== Running {n_total} questions through PRISM ===", flush=True)

    correct_by_cat: dict[str, int] = defaultdict(int)
    total_by_cat: dict[str, int] = defaultdict(int)
    overall_correct = 0
    latencies: list[float] = []
    per_q_in: list[int] = []
    per_q_out: list[int] = []
    qa_results: list[tuple[dict[str, Any], str, bool]] = []
    # v0.3.7 P5: map filtered loop index -> original Qid in the scored set,
    # so trace filenames reflect the *original* Qid even when --qids
    # restricts the run. Otherwise re-running --qids 40,41 overwrites
    # previous q01.json/q02.json files from the full run.
    orig_qid_by_filter_idx: dict[int, int] = {
        i + 1: orig_idx + 1
        for i, qa in enumerate(questions)
        for orig_idx, orig_qa in enumerate(all_filtered)
        if qa is orig_qa
    }

    t_bench_start = time.time()
    for i, qa in enumerate(questions, 1):
        cat = CATEGORY_NAME[qa["category"]]
        total_by_cat[cat] += 1

        before_in = bench_llm.input_tokens
        before_out = bench_llm.output_tokens

        # Use original Qid for trace filename (P5: --qids preserves history).
        orig_qid = orig_qid_by_filter_idx.get(i, i)
        trace_path = trace_dir / f"q{orig_qid:02d}.json" if trace_dir else None
        t0 = time.time()
        try:
            result = mc.answer(
                qa["question"],
                verbose=not args.quiet,
                trace_path=trace_path,
            )
            predicted = result.text
        except Exception as exc:
            predicted = f"(error: {exc})"
        elapsed = time.time() - t0

        in_q = bench_llm.input_tokens - before_in
        out_q = bench_llm.output_tokens - before_out
        per_q_in.append(in_q)
        per_q_out.append(out_q)
        latencies.append(elapsed)

        is_correct = strict_judge(qa["question"], qa["answer"], predicted, judge_llm)
        qa_results.append((qa, predicted, is_correct))
        if is_correct:
            overall_correct += 1
            correct_by_cat[cat] += 1

        sym = "[CORRECT ✅]" if is_correct else "[WRONG ❌]"
        # v0.3.7 P5: bump per-Q line truncation 40 -> 100 chars so a near-miss
        # is visible without grepping the per-Q table at the end.
        gold_short = _gold_to_str(qa["answer"])[:100]
        pred_short = predicted[:100]
        print(
            f"{_YELLOW}[Q{i:02d}/{n_total}] [{cat:10s}] {sym} | "
            f"overall={overall_correct}/{i} ({overall_correct / i * 100:.1f}%) | "
            f"in={in_q:5d} out={out_q:4d} | t={elapsed:.1f}s | "
            f"gold={gold_short!r} pred={pred_short!r}{_RESET}",
            flush=True,
        )

    elapsed = time.time() - t_bench_start

    # 3. PREDICTION vs GOLD TABLE — full text, no truncation
    print()
    print("=== PREDICTIONS vs GOLD ===")
    for i, (qa, predicted, is_correct) in enumerate(qa_results, 1):
        ok = "CORRECT ✅" if is_correct else "WRONG ❌"
        cat = CATEGORY_NAME[qa["category"]]
        gold = _gold_to_str(qa["answer"])
        print()
        print(f"Q{i:02d} [{cat}] [{ok}]")
        print(f"  Q:    {qa['question']}")
        print(f"  Gold: {gold}")
        print(f"  Pred: {predicted}")
    print()

    # 4. FINAL REPORT
    print()
    print("=== FINAL ===")
    print(f"Overall: {overall_correct}/{n_total} ({overall_correct / n_total * 100:.1f}%)")
    for code in SCORED_CATEGORIES:
        cat = CATEGORY_NAME[code]
        c = correct_by_cat[cat]
        t = total_by_cat[cat]
        pct = c / t * 100 if t else 0
        print(f"  {cat:10s} {c}/{t} ({pct:.1f}%)")
    if per_q_in:
        avg_in = sum(per_q_in) / len(per_q_in)
        avg_out = sum(per_q_out) / len(per_q_out)
        p50 = median(latencies)
        p95 = _percentile(latencies, 0.95)
        print(
            f"Tokens (per Q):  in={avg_in:.0f}  out={avg_out:.0f}  total={avg_in + avg_out:.0f}"
        )
        print(f"Latency (per Q): p50={p50:.2f}s  p95={p95:.2f}s")
    print(f"Elapsed: {elapsed:.1f}s")
    print(
        f"Bench tokens total: in={bench_llm.input_tokens - ingest_in:,} "
        f"out={bench_llm.output_tokens - ingest_out:,} "
        f"(plus ingest: in={ingest_in:,} out={ingest_out:,})"
    )
    # v0.3.7 P5: judge token cost reported separately so cost comparisons
    # against Mem0/MemMachine use the same denominator (we report total
    # = bench + judge for end-to-end, plus the breakdown so callers can
    # subtract the judge if they only want PRISM cost).
    print(
        f"Judge tokens: in={judge_llm.input_tokens:,} "
        f"out={judge_llm.output_tokens:,} "
        f"(judge calls: {judge_llm.calls})"
    )

    mc.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
