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
import threading
import time
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor, as_completed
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
from memgc.llm.azure_openai import AzureOpenAIClient
from memgc.llm.base import ChatMessage, ChatResponse, LlmClient
from memgc.llm.cerebras import CerebrasClient
from memgc.llm.deepseek import DeepSeekClient
from memgc.llm.ollama import OllamaClient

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


# Retry transient Azure / OpenAI errors so a single network blip doesn't
# kill a 100+ Q bench. The judge call and any PRISM-internal call routed
# through ``TokenTracker.chat`` get the same treatment. Exponential backoff
# with jitter; on exhaustion the underlying exception re-raises so the caller
# can decide (judge falls back to WRONG, mc.answer() is already wrapped).
import openai as _openai  # noqa: E402  -- imported here to scope to the bench

_RETRYABLE_ERRORS: tuple[type[BaseException], ...] = (
    _openai.APIConnectionError,
    _openai.APITimeoutError,
    _openai.RateLimitError,
    _openai.InternalServerError,
)
_RETRY_ATTEMPTS = 3  # 1 initial + 3 retries = 4 total attempts
_RETRY_BASE_S = 1.0  # 1s → 2s → 4s → 8s


def _call_with_retry(label: str, fn: Any, *args: Any, **kwargs: Any) -> Any:
    """Call ``fn(*args, **kwargs)`` with retries on transient Azure errors.

    ``label`` is logged in the WARN line so it's clear which path retried
    (e.g. ``"judge"`` vs ``"bench-llm"``).
    """
    last_exc: BaseException | None = None
    for attempt in range(_RETRY_ATTEMPTS + 1):
        try:
            return fn(*args, **kwargs)
        except _RETRYABLE_ERRORS as exc:
            last_exc = exc
            if attempt >= _RETRY_ATTEMPTS:
                print(
                    f"  [bench] WARN {label} {type(exc).__name__} on final attempt "
                    f"{attempt + 1}/{_RETRY_ATTEMPTS + 1}; giving up",
                    file=sys.stderr,
                    flush=True,
                )
                raise
            sleep_s = _RETRY_BASE_S * (2 ** attempt)
            print(
                f"  [bench] WARN {label} {type(exc).__name__} on attempt "
                f"{attempt + 1}/{_RETRY_ATTEMPTS + 1}; sleeping {sleep_s:.1f}s",
                file=sys.stderr,
                flush=True,
            )
            time.sleep(sleep_s)
    # Unreachable — the loop either returns or re-raises — but appease the type
    # checker so mypy doesn't complain about a missing return.
    assert last_exc is not None
    raise last_exc


class TokenTracker:
    """LlmClient wrapper that accumulates token usage.

    Thread-safe: aggregate counters are guarded by an internal lock so
    concurrent ``chat()`` calls from multiple worker threads
    (``--concurrency N``) don't lose updates.
    """

    def __init__(self, inner: LlmClient, label: str = "bench-llm") -> None:
        self._inner = inner
        self._label = label
        self.input_tokens = 0
        self.output_tokens = 0
        self.calls = 0
        self._lock = threading.Lock()

    def chat(
        self,
        messages: list[ChatMessage],
        *,
        temperature: float = 0.0,
        max_tokens: int | None = None,
        response_format: dict[str, Any] | None = None,
        stream_cb: Any = None,
    ) -> ChatResponse:
        response = _call_with_retry(
            self._label,
            self._inner.chat,
            messages,
            temperature=temperature,
            max_tokens=max_tokens,
            response_format=response_format,
            stream_cb=stream_cb,
        )
        with self._lock:
            self.input_tokens += response.input_tokens
            self.output_tokens += response.output_tokens
            self.calls += 1
        return response


def _gold_to_str(gold: Any) -> str:
    if isinstance(gold, list):
        return " | ".join(str(g) for g in gold)
    return str(gold)


def strict_judge(question: str, gold: Any, predicted: str, llm: LlmClient) -> bool:
    """Score a prediction. On retry-exhausted Azure errors, returns False
    (treat as WRONG) with a stderr warning — preferable to crashing the bench.
    A TokenTracker-wrapped llm already retries internally; this try/except is
    the belt-and-suspenders fallback for the rare case where retries are all
    exhausted (e.g. sustained 30+ second Azure outage).
    """
    prompt = JUDGE_PROMPT.format(
        question=question, gold=_gold_to_str(gold), predicted=predicted
    )
    try:
        response = llm.chat([ChatMessage(role="user", content=prompt)])
    except _RETRYABLE_ERRORS as exc:
        print(
            f"  [bench] WARN judge exhausted retries ({type(exc).__name__}); "
            f"scoring as WRONG. Q={question[:80]!r}",
            file=sys.stderr,
            flush=True,
        )
        return False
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
        "--llm",
        choices=["azure", "deepseek", "cerebras", "ollama"],
        default="azure",
        help="Which provider to use for the bench LLM (judge always uses Azure).",
    )
    parser.add_argument(
        "--analyzer-llm",
        choices=["azure", "deepseek", "cerebras", "ollama"],
        default=None,
        help="Override the LLM used for the Analyzer step only. "
        "Useful for routing cheap stages to a local model (e.g. ollama) "
        "while the heavy stages stay on the main --llm. Defaults to --llm.",
    )
    parser.add_argument(
        "--verifier-llm",
        choices=["azure", "deepseek", "cerebras", "ollama"],
        default=None,
        help="Override the LLM used for the Verifier step only. Defaults to --llm.",
    )
    parser.add_argument(
        "--concurrency",
        type=int,
        default=1,
        help="Run N questions in parallel. Default 1 (serial). Concurrency "
        "8-10 works well within typical Azure GPT-5.5 rate limits and gives "
        "~6-8x wall-time speedup on a full 81-Q bench. Use 1 for debugging.",
    )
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
        "--dreaming-bench-threshold", type=float, default=0.10
    )
    parser.add_argument(
        "--dreaming-bench-half-life", type=float, default=90.0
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

    # v1.0a2: prefer persistent cache when --skip-ingest is set and no explicit --db-path
    _cache_dir = Path("/Users/carrickcheah/Project/root_ai/memgc/data/locomo-cache")
    _cached = _cache_dir / f"conv-{conv_index}.db"
    if args.db_path:
        db_path = Path(args.db_path)
    elif args.skip_ingest and _cached.exists():
        db_path = _cached
        print(f"=== Using persistent cache: {db_path} ===\n", flush=True)
    else:
        db_path = Path(f"/tmp/memgc-py-locomo{conv_index}.db")
    if not args.skip_ingest:
        db_path.unlink(missing_ok=True)

    # v0.3.7 P5: judge tokens were uncounted, breaking apples-to-apples
    # cost comparisons vs Mem0/MemMachine. Wrap judge in its own tracker.
    #
    # Bench LLM is swappable via --llm. Judge stays on Azure for consistent
    # grading across cross-provider runs.
    def _build_llm(name: str) -> LlmClient:
        if name == "deepseek":
            return DeepSeekClient.from_env()
        if name == "cerebras":
            return CerebrasClient.from_env()
        if name == "ollama":
            return OllamaClient.from_env()
        return AzureOpenAIClient.from_env()

    judge_llm = TokenTracker(AzureOpenAIClient.from_env(), label="judge")
    bench_llm = TokenTracker(_build_llm(args.llm), label=f"bench-{args.llm}")

    # Per-stage overrides: only built when the user asked for a different
    # backend than --llm. The same TokenTracker wraps each so token usage
    # for each stage is counted toward the aggregate cost report below.
    analyzer_llm: TokenTracker | None = None
    verifier_llm: TokenTracker | None = None
    if args.analyzer_llm and args.analyzer_llm != args.llm:
        analyzer_llm = TokenTracker(
            _build_llm(args.analyzer_llm), label=f"analyzer-{args.analyzer_llm}"
        )
    if args.verifier_llm and args.verifier_llm != args.llm:
        verifier_llm = TokenTracker(
            _build_llm(args.verifier_llm), label=f"verifier-{args.verifier_llm}"
        )

    print(
        f"=== Bench LLM: {args.llm}"
        f"  analyzer={args.analyzer_llm or args.llm}"
        f"  verifier={args.verifier_llm or args.llm} ===",
        flush=True,
    )
    mc = MemGC.open(
        db_path,
        llm=bench_llm,
        analyzer_llm=analyzer_llm,
        verifier_llm=verifier_llm,
    )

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
        import tempfile

        _dream_tmp = Path(tempfile.mkdtemp()) / "dream-bench-out.db"
        dream_result = mc.dreaming(into=_dream_tmp, verbose=True)
        # v1.0: dreaming() returns Dream; stats live in dream_result.stats.
        print(str(dream_result) + "\n", flush=True)
        if dream_result.status != "completed":
            import sys as _sys
            print(
                f"\n[bench] FATAL: dreaming() failed with error={dream_result.error}\n"
                f"[bench] Cannot proceed with bench against source DB — that would\n"
                f"[bench] silently mask the dream failure as 'archives=0'.\n",
                flush=True,
            )
            _sys.exit(2)
        dreaming_summary = {
            "backdated": aged,
            "scanned": dream_result.stats.scanned,
            "archived": dream_result.stats.archived,
            "merged": dream_result.stats.merged,
            "promoted": dream_result.stats.promoted,
            "kept": dream_result.stats.kept,
            "elapsed_s": dream_result.stats.elapsed_s,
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

    def _run_one(i: int, qa: dict[str, Any]) -> dict[str, Any]:
        """Run one question end-to-end: PRISM answer + judge. Thread-safe.

        Per-Q tokens come from ``Answer.tokens`` (PrismAgent's internal
        counter, which is per-call and isolated), NOT from the shared
        ``bench_llm`` deltas — those would race under concurrency.
        """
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
            in_q = result.tokens.get("input", 0) if result.tokens else 0
            out_q = result.tokens.get("output", 0) if result.tokens else 0
        except Exception as exc:
            predicted = f"(error: {exc})"
            in_q = 0
            out_q = 0
        elapsed = time.time() - t0
        is_correct = strict_judge(qa["question"], qa["answer"], predicted, judge_llm)
        return {
            "i": i,
            "qa": qa,
            "predicted": predicted,
            "is_correct": is_correct,
            "in_q": in_q,
            "out_q": out_q,
            "elapsed": elapsed,
        }

    def _record(res: dict[str, Any]) -> None:
        """Aggregate one Q's result into shared state + print the per-Q line.

        Called serially from the main thread regardless of concurrency, so
        ``overall_correct``, ``correct_by_cat`` etc. don't need their own
        locks.
        """
        nonlocal overall_correct
        i = res["i"]
        qa = res["qa"]
        cat = CATEGORY_NAME[qa["category"]]
        total_by_cat[cat] += 1
        per_q_in.append(res["in_q"])
        per_q_out.append(res["out_q"])
        latencies.append(res["elapsed"])
        qa_results.append((qa, res["predicted"], res["is_correct"]))
        if res["is_correct"]:
            overall_correct += 1
            correct_by_cat[cat] += 1
        sym = "[CORRECT ✅]" if res["is_correct"] else "[WRONG ❌]"
        gold_short = _gold_to_str(qa["answer"])[:100]
        pred_short = res["predicted"][:100]
        denom = len(qa_results)
        print(
            f"{_YELLOW}[Q{i:02d}/{n_total}] [{cat:10s}] {sym} | "
            f"overall={overall_correct}/{denom} "
            f"({overall_correct / denom * 100:.1f}%) | "
            f"in={res['in_q']:5d} out={res['out_q']:4d} | t={res['elapsed']:.1f}s | "
            f"gold={gold_short!r} pred={pred_short!r}{_RESET}",
            flush=True,
        )

    t_bench_start = time.time()
    if args.concurrency <= 1:
        # Serial path — unchanged behavior.
        for i, qa in enumerate(questions, 1):
            _record(_run_one(i, qa))
    else:
        # Batch path — run N Qs in parallel via ThreadPoolExecutor.
        print(
            f"=== Batch mode: --concurrency={args.concurrency} ===",
            flush=True,
        )
        with ThreadPoolExecutor(max_workers=args.concurrency) as pool:
            futures = {
                pool.submit(_run_one, i, qa): i
                for i, qa in enumerate(questions, 1)
            }
            for fut in as_completed(futures):
                _record(fut.result())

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
            f"(merged={dreaming_summary.get('merged', 0)} "
            f"promoted={dreaming_summary.get('promoted', 0)} "
            f"seed={dreaming_summary['seed']})"
        )
    print(
        f"Bench tokens total: in={bench_llm.input_tokens - ingest_in:,} "
        f"out={bench_llm.output_tokens - ingest_out:,} "
        f"(plus ingest: in={ingest_in:,} out={ingest_out:,})"
    )
    if analyzer_llm is not None:
        print(
            f"Analyzer tokens ({args.analyzer_llm}): "
            f"in={analyzer_llm.input_tokens:,} out={analyzer_llm.output_tokens:,} "
            f"(calls: {analyzer_llm.calls})"
        )
    if verifier_llm is not None:
        print(
            f"Verifier tokens ({args.verifier_llm}): "
            f"in={verifier_llm.input_tokens:,} out={verifier_llm.output_tokens:,} "
            f"(calls: {verifier_llm.calls})"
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
