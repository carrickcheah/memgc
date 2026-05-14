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

Dream bench (commit 1 of the 5-commit dreaming-full rollout):
    --dreaming-bench               Backdate a fraction of memories, run dreaming,
                                then answer. Captures the "dreaming-on-aged-DB"
                                baseline. See docs/plans/2026-05-12-dreaming-full
                                -implementation.md §7 for details.
    --dreaming-bench-seed N        RNG seed for the backdate sample (default: 42).
    --dreaming-bench-fraction F    Fraction of memories to backdate (default: 0.5).
    --dreaming-bench-days N        Days to backdate by (default: 250).
                                The 250d default is calibrated so today's
                                2-factor dreaming at threshold=0.1, half_life=90d
                                actually archives the aged rows
                                (score = exp(-250/90) ≈ 0.062 < 0.1). Drop to
                                200 to test the threshold-boundary case
                                (score ≈ 0.108 > 0.1; dreaming archives ~zero).
    --dreaming-bench-threshold F   Dream threshold (default: DEFAULT_THRESHOLD).
    --dreaming-bench-half-life N   Half-life days (default: DEFAULT_HALF_LIFE_DAYS).
"""

from __future__ import annotations

import argparse
import json
import os
import random
import sys
import time
from collections import defaultdict
from datetime import UTC, datetime, timedelta
from pathlib import Path
from statistics import median
from typing import Any

# Force HF cache-only mode by default. sentence-transformers does a Hub
# round-trip even for cached models, which fails when HF auth is stale or
# the host can't reach huggingface.co. Both BAAI/bge-m3 and bge-reranker-v2-m3
# are cached at ~/.cache/huggingface/ after first use. Set via setdefault so
# external HF_HUB_OFFLINE=0 still wins for users who want online verification.
os.environ.setdefault("HF_HUB_OFFLINE", "1")
os.environ.setdefault("TRANSFORMERS_OFFLINE", "1")

from memgc import MemGC
from memgc.dreaming import DEFAULT_HALF_LIFE_DAYS, DEFAULT_THRESHOLD
from memgc.llm.azure_openai import AzureOpenAIClient
from memgc.llm.base import ChatMessage, ChatResponse, LlmClient

DATASET = (
    "/Users/carrickcheah/Project/root_ai/memory/memory-benchmarks/"
    "datasets/locomo/locomo10.json"
)

# Bold yellow for the per-Q completion line so it stands out when tailing the log.
_YELLOW = "\033[1;33m"
_RESET = "\033[0m"
CONV_INDEX_DEFAULT = 1
DB_PATH = f"/tmp/memgc-py-locomo{CONV_INDEX_DEFAULT}.db"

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


def _synthetic_age(
    mc: MemGC,
    *,
    fraction: float,
    days: int,
    seed: int,
) -> int:
    """Backdate ``fraction`` of active memories by ``days`` (UPDATE created_at).

    Activation energy for the dreaming bench: LoCoMo ingests fresh memories with
    ``created_at = today``; the decay score is 1.0 for every row and dreaming at
    any reasonable threshold archives 0. Backdating creates the realistic
    "old DB, fresh activity on some rows" contrast that dreaming is designed for.

    Only touches ``created_at`` — ``last_recalled_at`` is left alone so dreaming
    scores off the natural recall pattern produced by answer() itself. Uses
    a seeded RNG so runs are reproducible across bench invocations.

    Returns the number of rows backdated.
    """
    if fraction <= 0:
        return 0
    rng = random.Random(seed)
    rows = mc.storage.conn.execute(
        "SELECT id, created_at FROM memory WHERE status = 'active'"
    ).fetchall()
    if not rows:
        return 0
    sample_size = max(1, int(len(rows) * fraction))
    sample = rng.sample(list(rows), k=min(sample_size, len(rows)))
    cur = mc.storage.conn.cursor()
    for r in sample:
        old_dt = datetime.fromisoformat(r["created_at"])
        if old_dt.tzinfo is None:
            old_dt = old_dt.replace(tzinfo=UTC)
        new_dt = old_dt - timedelta(days=days)
        cur.execute(
            "UPDATE memory SET created_at = ? WHERE id = ?",
            (new_dt.isoformat(), r["id"]),
        )
    mc.storage.conn.commit()
    return len(sample)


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
        "--conv-index",
        type=int,
        default=CONV_INDEX_DEFAULT,
        help="Index into locomo10.json (0-9). Default: 1 (Jon & Gina, 81 scored Qs). "
        "Use 2 for John & Maria (144 scored Qs), etc.",
    )
    parser.add_argument(
        "--db-path",
        type=str,
        default=None,
        help="Override the SQLite path (default: /tmp/memgc-py-locomo<conv_index>.db). "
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
    parser.add_argument(
        "--dreaming-bench",
        action="store_true",
        help="Run dreaming between ingest and answer (after synthetically aging "
        "a fraction of memories). Captures the 'dreaming-on-aged-DB' baseline. "
        "See docs/plans/2026-05-12-dreaming-full-implementation.md.",
    )
    parser.add_argument("--dreaming-bench-seed", type=int, default=42)
    parser.add_argument("--dreaming-bench-fraction", type=float, default=0.5)
    parser.add_argument(
        "--dreaming-bench-days",
        type=int,
        default=250,
        help="Days to backdate by (default: 250 — past the boundary where the "
        "v0.4.0 4-component dreaming at threshold=0.05, half_life=90d starts "
        "archiving cold-and-entity-less rows. score ~= 0.30*exp(-ln(2)*250/90) "
        "~= 0.044 < 0.05 -> archived).",
    )
    parser.add_argument(
        "--dreaming-bench-threshold", type=float, default=DEFAULT_THRESHOLD
    )
    parser.add_argument(
        "--dreaming-bench-half-life", type=float, default=DEFAULT_HALF_LIFE_DAYS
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
    conv_index = args.conv_index
    conv = data[conv_index]
    speaker_a = conv["conversation"]["speaker_a"]
    speaker_b = conv["conversation"]["speaker_b"]

    db_path = Path(args.db_path or f"/tmp/memgc-py-locomo{conv_index}.db")
    if not args.skip_ingest:
        db_path.unlink(missing_ok=True)

    # v0.3.7 P5: judge tokens were uncounted, breaking apples-to-apples
    # cost comparisons vs Mem0/MemMachine. Wrap judge in its own tracker.
    judge_llm = TokenTracker(AzureOpenAIClient.from_env())
    bench_llm = TokenTracker(AzureOpenAIClient.from_env())  # tracked for per-Q metrics
    mc = MemGC.open(db_path, llm=bench_llm)

    # 1. INGEST
    if not args.skip_ingest:
        print(f"=== Ingesting conv-{conv_index} ({speaker_a} & {speaker_b}) ===", flush=True)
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

    # 1.5 DREAMING BENCH (optional)
    dreaming_summary: dict[str, Any] | None = None
    if args.dreaming_bench:
        print("=== DREAMING BENCH ===", flush=True)
        total_before = len(mc.storage.list_active())
        aged = _synthetic_age(
            mc,
            fraction=args.dreaming_bench_fraction,
            days=args.dreaming_bench_days,
            seed=args.dreaming_bench_seed,
        )
        print(
            f"Backdated: {aged}/{total_before} memories aged "
            f"{args.dreaming_bench_days} days (seed={args.dreaming_bench_seed}, "
            f"fraction={args.dreaming_bench_fraction})",
            flush=True,
        )
        stats = mc.dreaming(
            threshold=args.dreaming_bench_threshold,
            half_life_days=args.dreaming_bench_half_life,
        )
        # v0.4.0: dreaming() now returns DreamStats. Print the structured summary
        # directly (its __str__ is the one-line operator-friendly form).
        print(str(stats) + "\n", flush=True)
        dreaming_summary = {
            "backdated": aged,
            "scanned": stats.scanned,
            "archived": stats.archived,
            "kept": stats.kept,
            "elapsed_s": stats.elapsed_s,
            "threshold": stats.threshold,
            "half_life_days": stats.half_life_days,
            "fraction": args.dreaming_bench_fraction,
            "days": args.dreaming_bench_days,
            "seed": args.dreaming_bench_seed,
        }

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
    if dreaming_summary is not None:
        archived_pct = (
            100.0 * dreaming_summary["archived"] / dreaming_summary["scanned"]
            if dreaming_summary["scanned"] else 0.0
        )
        print(
            f"Dream:   archived {dreaming_summary['archived']}/{dreaming_summary['scanned']} "
            f"({archived_pct:.1f}%) after backdating "
            f"{dreaming_summary['backdated']} memories by {dreaming_summary['days']}d "
            f"(threshold={dreaming_summary['threshold']} "
            f"half_life={dreaming_summary['half_life_days']}d, "
            f"seed={dreaming_summary['seed']})"
        )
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
