"""dreaming() v1.0 orchestrator — wires all six phases.

Pipeline:
    Phase 0  Copy          clone_to_path → out_storage
    Phase 1  Load          list_active_extracted + entity_counts + recall_signals
    Phase 2  Score         weighted_score → partition HOT / BORDER / COLD
    Phase 3  Cluster       cluster_candidates on BORDER | COLD
    Phase 4  Judge         judge_cluster per cluster (ThreadPoolExecutor)
    Phase 5  Insight Mine  mine_insights_from_session per session (ThreadPoolExecutor)
    Phase 6  Commit        archive / promote / insert insights / write dream_log + diary

All mutations land on the COPY (out_storage); the source DB is never touched.
"""

from __future__ import annotations

import concurrent.futures
import contextlib
import sys
import time
import uuid
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor, as_completed
from datetime import UTC, datetime
from pathlib import Path
from typing import TYPE_CHECKING, Any

from ..schema import Memory, RecallSignals
from .cluster import Cluster, cluster_candidates
from .diary import write_diary
from .insight import InsightFact, InsightSessionResult, mine_insights_from_session
from .judge import JudgeDecision, JudgeOutcome, judge_cluster
from .score import DEFAULT_HALF_LIFE_DAYS, DEFAULT_WEIGHTS, ScoreWeights, weighted_score
from .types import (
    Dream,
    DreamError,
    DreamErrorType,
    DreamEvent,
    DreamStats,
    PromotionGates,
)

if TYPE_CHECKING:
    from ..memgc import MemGC
    from ..storage import Storage

# Partition thresholds (not operator-tunable in v1)
_TAU_KEEP = 0.30
_TAU_COLD = 0.10

_DEFAULT_GATES = PromotionGates()


def _now_iso() -> str:
    return datetime.now(UTC).isoformat()


def _log(verbose: bool, msg: str) -> None:
    if verbose:
        sys.stderr.write(f"[dream] {msg}\n")
        sys.stderr.flush()


def _emit(
    on_event: Callable[[DreamEvent], None] | None,
    verbose: bool,
    phase: str,
    sub_phase: int,
    summary: str,
    elapsed_s: float,
    **detail: object,
) -> None:
    """Emit a DreamEvent: stderr if verbose, callback if given.

    Callback exceptions are caught and silenced — never let a user callback
    crash the pipeline.
    """
    if verbose:
        sys.stderr.write(f"[dream] {phase}.{sub_phase} ({elapsed_s:.2f}s): {summary}\n")
        sys.stderr.flush()
    if on_event is not None:
        with contextlib.suppress(Exception):
            on_event(DreamEvent(
                phase=phase,  # type: ignore[arg-type]
                sub_phase=sub_phase,
                summary=summary,
                elapsed_s=elapsed_s,
                detail=dict(detail),
            ))


def dreaming(
    mc: MemGC,
    *,
    into: str | Path,
    instructions: str | None = None,
    sessions: list[str] | None = None,
    gates: PromotionGates | None = None,
    timeout_s: float = 600.0,
    diary_path: str | Path | None = None,
    verbose: bool = False,
    on_event: Any = None,
    _experimental_weights: ScoreWeights | None = None,
) -> Dream:
    """Top-level dreaming() orchestrator.

    Clones the source DB, scores every active memory, clusters cold
    candidates, runs the LLM Judge per cluster, mines insights from
    linked sessions, then commits all decisions to the output DB.

    The source DB is never mutated — all writes go to ``into``.

    Args:
        mc:                    MemGC instance (provides embedder + llm + storage).
        into:                  Destination path for the output DB.
        instructions:          Optional operator hint threaded into Judge + Insight prompts.
        sessions:              Extra session IDs to mine insights from (beyond those
                               linked to candidate memories by provenance).
        gates:                 Multi-gate promotion criteria. Defaults to
                               PromotionGates() (min_score=0.15, min_recall=1,
                               min_queries=1).
        timeout_s:             Wall-clock timeout for the full pipeline (default 600s).
        diary_path:            Where to write the narrative diary. Defaults to
                               ``<into_path>.diary.md`` if None.
        verbose:               Print per-phase trace to stderr.
        on_event:              Optional callback(DreamEvent) for programmatic monitoring.
        _experimental_weights: Override the 6-component score weights (internal/testing).

    Returns:
        Dream(status='completed'|'failed', output_path, diary_path, stats, error, ...).
        On failure, the output DB may be partially written or absent; the source is
        always untouched.
    """
    started_at = _now_iso()
    into_path = Path(into)
    diary_p = Path(diary_path) if diary_path is not None else Path(str(into_path) + ".diary.md")
    eff_gates = gates or _DEFAULT_GATES
    eff_weights = _experimental_weights or DEFAULT_WEIGHTS
    dream_id = str(uuid.uuid4())

    def _fail(
        error_type: DreamErrorType,
        message: str,
        phase: int,
    ) -> Dream:
        return Dream(
            status="failed",
            output_path=None,
            diary_path=None,
            instructions=instructions,
            stats=DreamStats(),
            error=DreamError(type=error_type, message=message, phase=phase),
            started_at=started_at,
            ended_at=_now_iso(),
        )

    # ------------------------------------------------------------------ #
    # Phase 0 — Copy                                                       #
    # ------------------------------------------------------------------ #
    t0 = time.time()
    _log(verbose, f"phase0.copy: cloning → {into_path}")
    try:
        mc.storage.clone_to_path(into_path)
    except FileExistsError as exc:
        _log(verbose, f"phase0.copy: BLOCKED — {exc}")
        return _fail(DreamErrorType.OUTPUT_PATH_BLOCKED, str(exc), 0)
    except Exception as exc:
        _log(verbose, f"phase0.copy: FAILED — {exc}")
        return _fail(DreamErrorType.INTERNAL_ERROR, str(exc), 0)

    _emit(on_event, verbose, phase="light", sub_phase=0,
          summary="copy complete", elapsed_s=time.time() - t0)

    # Open the cloned DB for mutations
    from ..storage import Storage  # local import avoids circularity

    try:
        out_storage = Storage(into_path)
    except Exception as exc:
        return _fail(DreamErrorType.INTERNAL_ERROR, f"failed to open output DB: {exc}", 0)

    ex = concurrent.futures.ThreadPoolExecutor(max_workers=1)
    try:
        future = ex.submit(
            _run_pipeline,
            mc=mc,
            out_storage=out_storage,
            into_path=into_path,
            diary_p=diary_p,
            dream_id=dream_id,
            instructions=instructions,
            sessions=sessions or [],
            eff_gates=eff_gates,
            eff_weights=eff_weights,
            started_at=started_at,
            verbose=verbose,
            on_event=on_event,
            t0=t0,
        )
        try:
            return future.result(timeout=timeout_s)
        except concurrent.futures.TimeoutError:
            _log(verbose, f"pipeline exceeded {timeout_s}s budget — aborting")
            return _fail(
                DreamErrorType.TIMEOUT,
                f"pipeline exceeded {timeout_s}s budget",
                -1,
            )
        except Exception as exc:
            _log(verbose, f"UNEXPECTED error in pipeline: {exc}")
            return _fail(DreamErrorType.INTERNAL_ERROR, str(exc), -1)
    finally:
        ex.shutdown(wait=False, cancel_futures=True)
        out_storage.close()


def _run_pipeline(
    *,
    mc: MemGC,
    out_storage: Storage,
    into_path: Path,
    diary_p: Path,
    dream_id: str,
    instructions: str | None,
    sessions: list[str],
    eff_gates: PromotionGates,
    eff_weights: ScoreWeights,
    started_at: str,
    verbose: bool,
    on_event: Callable[[DreamEvent], None] | None,
    t0: float,
) -> Dream:
    """Inner pipeline — runs on the already-cloned out_storage."""
    phase_times: dict[str, float] = {}

    # ------------------------------------------------------------------ #
    # Phase 1 — Load                                                       #
    # ------------------------------------------------------------------ #
    t1 = time.time()
    memories = out_storage.list_active_extracted()
    memory_ids = [m.id for m in memories]
    entity_counts = out_storage.entity_counts_for(memory_ids)
    recall_sigs = out_storage.recall_signals_for(memory_ids)

    # Identify sessions linked to all active memories (for insight mining)
    linked_session_ids = out_storage.list_sessions_linked_to_memories(memory_ids)

    phase_times["load"] = time.time() - t1
    _emit(on_event, verbose, phase="light", sub_phase=1,
          summary=f"{len(memories)} memories, {len(linked_session_ids)} linked sessions",
          elapsed_s=phase_times["load"],
          memory_count=len(memories), session_count=len(linked_session_ids))

    # ------------------------------------------------------------------ #
    # Phase 2 — Score + Partition                                          #
    # ------------------------------------------------------------------ #
    t2 = time.time()
    now = datetime.now(UTC)
    hot_ids: list[str] = []
    candidate_memories: list[Memory] = []  # BORDER | COLD

    for m in memories:
        ec = entity_counts.get(m.id, 0)
        sig = recall_sigs.get(m.id, RecallSignals(0.0, 0, 0))
        score = weighted_score(m, now, DEFAULT_HALF_LIFE_DAYS, eff_weights, ec, sig)
        if score >= _TAU_KEEP:
            hot_ids.append(m.id)
        else:
            candidate_memories.append(m)

    phase_times["score"] = time.time() - t2
    _emit(on_event, verbose, phase="light", sub_phase=2,
          summary=f"hot={len(hot_ids)} candidates={len(candidate_memories)}",
          elapsed_s=phase_times["score"],
          hot=len(hot_ids), candidates=len(candidate_memories))

    # ------------------------------------------------------------------ #
    # Phase 3 — Cluster                                                    #
    # ------------------------------------------------------------------ #
    t3 = time.time()
    cand_ids = [m.id for m in candidate_memories]

    # Build entity_links: memory_id -> set[entity_id] for candidates
    entity_links: dict[str, set[int]] = {}
    if cand_ids:
        placeholders = ",".join("?" * len(cand_ids))
        rows = out_storage.conn.execute(
            f"SELECT memory_id, entity_id FROM memory_entity "
            f"WHERE memory_id IN ({placeholders})",
            cand_ids,
        ).fetchall()
        for r in rows:
            entity_links.setdefault(r[0], set()).add(int(r[1]))

    clusters = cluster_candidates(candidate_memories, entity_links)
    phase_times["cluster"] = time.time() - t3
    _emit(on_event, verbose, phase="rem", sub_phase=3,
          summary=f"{len(clusters)} clusters from {len(candidate_memories)} candidates",
          elapsed_s=phase_times["cluster"],
          clusters=len(clusters), candidates=len(candidate_memories))

    # ------------------------------------------------------------------ #
    # Phase 4 — Judge (parallel)                                           #
    # ------------------------------------------------------------------ #
    t4 = time.time()
    # Build memory lookup for this storage
    mem_by_id = {m.id: m for m in candidate_memories}

    # Load linked session quotes for all candidates (best-effort)
    linked_quotes_cache: dict[str, list[dict[str, str]]] = {}
    for sid in linked_session_ids[:10]:  # cap at 10 sessions to avoid prompt bloat
        msgs = out_storage.load_messages_for_session(sid)
        if msgs:
            linked_quotes_cache[sid] = msgs

    all_linked_quotes: list[dict[str, str]] = []
    for msgs in linked_quotes_cache.values():
        all_linked_quotes.extend(msgs[:5])  # 5 quotes per session as context

    judge_outcomes: dict[int, JudgeOutcome] = {}

    def _judge_one(cluster: Cluster) -> tuple[int, JudgeOutcome]:
        cluster_mems = [mem_by_id[mid] for mid in cluster.memory_ids if mid in mem_by_id]
        outcome = judge_cluster(
            cluster_memories=cluster_mems,
            linked_quotes=all_linked_quotes,
            instructions=instructions,
            llm=mc.llm,
        )
        return cluster.cluster_id, outcome

    if clusters:
        with ThreadPoolExecutor(max_workers=8) as executor:
            judge_futures = {executor.submit(_judge_one, c): c for c in clusters}
            for judge_future in as_completed(judge_futures):
                cid, judge_out = judge_future.result()
                judge_outcomes[cid] = judge_out
                # Per-cluster decision visibility (per CLAUDE.md "ALWAYS verbose")
                cluster_obj = next(c for c in clusters if c.cluster_id == cid)
                n_members = len(cluster_obj.memory_ids)
                preview = (judge_out.reason or "")[:60]
                _log(
                    verbose,
                    f"  cluster {cid} ({n_members} mem) → {judge_out.decision.value}: {preview}",
                )

    phase_times["judge"] = time.time() - t4
    _emit(on_event, verbose, phase="deep", sub_phase=4,
          summary=f"{len(judge_outcomes)} outcomes",
          elapsed_s=phase_times["judge"],
          outcomes=len(judge_outcomes))

    # ------------------------------------------------------------------ #
    # Phase 5 — Insight Mining (parallel)                                  #
    # ------------------------------------------------------------------ #
    t5 = time.time()
    all_session_ids = list(dict.fromkeys(linked_session_ids + sessions))  # dedupe + preserve order
    all_insights: list[InsightFact] = []
    all_insight_results: list[InsightSessionResult] = []  # for accurate per-call token counting
    insight_summaries: list[dict[str, object]] = []

    # Pre-load all session messages on the main thread so workers don't access
    # out_storage's SQLite connection across threads (check_same_thread default).
    pre_loaded_messages: dict[str, list[dict[str, str]]] = {
        sid: out_storage.load_messages_for_session(sid)
        for sid in all_session_ids
    }

    def _mine_one(session_id: str) -> InsightSessionResult:
        msgs = pre_loaded_messages[session_id]
        if not msgs:
            return InsightSessionResult(facts=[], tokens_in=0, tokens_out=0)
        return mine_insights_from_session(
            session_messages=msgs,
            existing_memories=memories,
            instructions=instructions,
            llm=mc.llm,
        )

    if all_session_ids:
        with ThreadPoolExecutor(max_workers=8) as executor:
            insight_futures = {executor.submit(_mine_one, sid): sid for sid in all_session_ids}
            for ins_future in as_completed(insight_futures):
                ins_result: InsightSessionResult = ins_future.result()
                all_insight_results.append(ins_result)
                all_insights.extend(ins_result.facts)

    phase_times["insight"] = time.time() - t5
    _emit(on_event, verbose, phase="rem", sub_phase=5,
          summary=f"{len(all_insights)} insights from {len(all_session_ids)} sessions",
          elapsed_s=phase_times["insight"],
          insights=len(all_insights), sessions=len(all_session_ids))

    # ------------------------------------------------------------------ #
    # Phase 6 — Commit                                                     #
    # ------------------------------------------------------------------ #
    t6 = time.time()

    # Pre-compute recall signals for gate checking
    recall_sig_by_id = recall_sigs

    # Collect what to archive, merge, prune
    archive_ids: list[str] = []
    merged_ids: list[str] = []
    canonical_per_cluster: dict[int, str] = {}  # cluster_id -> canon Memory.id (UUID)
    decision_summaries: list[dict[str, object]] = []
    decision_counts: dict[str, int] = {"KEEP": 0, "ARCHIVE": 0, "MERGE": 0, "PRUNE": 0}

    total_llm_calls = len(judge_outcomes) + len(all_session_ids)
    total_tokens_in = sum(o.tokens_in for o in judge_outcomes.values())
    total_tokens_out = sum(o.tokens_out for o in judge_outcomes.values())
    # Sum tokens once per session call (not once per fact — that was the Nx overcount bug).
    for r in all_insight_results:
        total_tokens_in += r.tokens_in
        total_tokens_out += r.tokens_out

    for cluster in clusters:
        clus_outcome: JudgeOutcome | None = judge_outcomes.get(cluster.cluster_id)
        if clus_outcome is None:
            continue

        dec = clus_outcome.decision
        decision_counts[str(dec)] = decision_counts.get(str(dec), 0) + 1

        decision_summaries.append({
            "cluster_id": cluster.cluster_id,
            "decision": str(dec),
            "reason": clus_outcome.reason,
            "archive_ids": clus_outcome.archive_ids,
        })

        if dec is JudgeDecision.ARCHIVE:
            # Apply promotion gates: only archive if ALL three gates fail
            for mid in clus_outcome.archive_ids:
                mem: Memory | None = mem_by_id.get(mid)
                sig = recall_sig_by_id.get(mid, RecallSignals(0.0, 0, 0))
                ec = entity_counts.get(mid, 0)
                if mem is not None:
                    score = weighted_score(mem, now, DEFAULT_HALF_LIFE_DAYS, eff_weights, ec, sig)
                else:
                    score = 0.0
                if eff_gates.archives(score, sig.total_hits, sig.distinct_queries):
                    archive_ids.append(mid)

        elif dec is JudgeDecision.MERGE:
            # Insert canonical summary; mark originals for archive
            if clus_outcome.canonical_memory:
                canon_mem = Memory(
                    text=clus_outcome.canonical_memory,
                    embedding=mc.embedder.embed_one(clus_outcome.canonical_memory),
                    kind="summary",
                )
                try:
                    out_storage.insert(canon_mem)
                    canonical_per_cluster[cluster.cluster_id] = canon_mem.id
                except Exception:
                    pass  # insert failure is non-fatal; keep originals
            # I3 fix: MERGE archive_ids must respect PromotionGates — same check
            # as ARCHIVE/PRUNE so a gate-protected member is not silently archived.
            for mid in clus_outcome.archive_ids:
                merged_ids.append(mid)
                mem_m: Memory | None = mem_by_id.get(mid)
                sig_m = recall_sig_by_id.get(mid, RecallSignals(0.0, 0, 0))
                ec_m = entity_counts.get(mid, 0)
                if mem_m is not None:
                    score_m = weighted_score(
                        mem_m, now, DEFAULT_HALF_LIFE_DAYS, eff_weights, ec_m, sig_m
                    )
                else:
                    score_m = 0.0
                if eff_gates.archives(score_m, sig_m.total_hits, sig_m.distinct_queries):
                    archive_ids.append(mid)

        elif dec is JudgeDecision.PRUNE:
            for mid in clus_outcome.archive_ids:
                prune_mem: Memory | None = mem_by_id.get(mid)
                sig = recall_sig_by_id.get(mid, RecallSignals(0.0, 0, 0))
                ec = entity_counts.get(mid, 0)
                if prune_mem is not None:
                    score = weighted_score(
                        prune_mem, now, DEFAULT_HALF_LIFE_DAYS, eff_weights, ec, sig
                    )
                else:
                    score = 0.0
                if eff_gates.archives(score, sig.total_hits, sig.distinct_queries):
                    archive_ids.append(mid)

    # Dedupe archive list
    archive_ids = list(dict.fromkeys(archive_ids))

    # Archive
    if archive_ids:
        out_storage.archive_many(archive_ids)
        out_storage.delete_orphan_entity_links(archive_ids)

    # Promote HOT memories (stamp promoted_at)
    if hot_ids:
        out_storage.promote_many(hot_ids)

    # Insert insights as kind='insight', status='active'
    insight_ids: list[str] = []
    for fact in all_insights:
        ins_mem = Memory(
            text=fact.text,
            speaker=fact.speaker,
            embedding=[0.0] * 1024,  # placeholder — not yet recallable
            kind="insight",
            status="active",
        )
        try:
            out_storage.insert(ins_mem)
            insight_ids.append(ins_mem.id)
            insight_summaries.append({"text": fact.text})
        except Exception:
            pass

    elapsed_s = time.time() - t0

    stats = DreamStats(
        scanned=len(memories),
        archived=len(archive_ids),
        merged=len(merged_ids),
        promoted=len(hot_ids),
        kept=len(memories) - len(archive_ids),
        insights_pending=len(insight_ids),
        elapsed_s=elapsed_s,
        elapsed_per_phase=phase_times,
        llm_calls=total_llm_calls,
        llm_tokens_in=total_tokens_in,
        llm_tokens_out=total_tokens_out,
        decisions=decision_counts,
        archived_ids=archive_ids,
        merged_ids=merged_ids,
        insight_ids=insight_ids,
    )

    # Write dream_log row to output DB
    out_storage.append_dream_log(
        dream_id=dream_id,
        source_db_path=str(mc.db_path),
        output_db_path=str(into_path),
        instructions=instructions,
        status="completed",
        error_type=None,
        error_message=None,
        scanned=stats.scanned,
        archived=stats.archived,
        merged=stats.merged,
        promoted=stats.promoted,
        insights_pending=stats.insights_pending,
        elapsed_s=stats.elapsed_s,
        started_at=started_at,
        ended_at=_now_iso(),
    )

    # Write decision rows
    for cluster in clusters:
        dec_outcome: JudgeOutcome | None = judge_outcomes.get(cluster.cluster_id)
        if dec_outcome is None:
            continue
        out_storage.append_dream_decision(
            dream_id=dream_id,
            cluster_id=cluster.cluster_id,
            decision=str(dec_outcome.decision),
            reason=dec_outcome.reason,
            archived_ids=dec_outcome.archive_ids,
            canonical_id=canonical_per_cluster.get(cluster.cluster_id),
        )

    # Write diary
    write_diary(
        diary_path=diary_p,
        dream_id=dream_id,
        source_db_path=mc.db_path,
        output_db_path=into_path,
        instructions=instructions,
        stats=stats,
        decision_summaries=decision_summaries,
        insight_summaries=insight_summaries,
    )

    phase_times["commit"] = time.time() - t6
    _emit(
        on_event, verbose, phase="deep", sub_phase=6,
        summary=(
            f"archived={len(archive_ids)} promoted={len(hot_ids)} insights={len(insight_ids)}"
        ),
        elapsed_s=phase_times["commit"],
        archived=len(archive_ids), promoted=len(hot_ids), insights=len(insight_ids),
    )

    ended_at = _now_iso()
    _log(
        verbose,
        f"done ({elapsed_s:.2f}s total): {stats.scanned} scanned, {stats.archived} archived",
    )

    return Dream(
        status="completed",
        output_path=into_path,
        diary_path=diary_p,
        instructions=instructions,
        stats=stats,
        error=None,
        started_at=started_at,
        ended_at=ended_at,
    )
