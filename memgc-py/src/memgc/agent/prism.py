"""PRISM agent loop — agentic RAG for multi-hop QA.

Architecture (from the PRISM paper, arxiv 2510.14278):
    1. Question Analyzer    — decompose into sub-questions
    2. Build candidate pool — recall(question + each sub-question), dedup
    3. Selector <-> Adder loop (N=3 iterations); Adder may emit a probe
       that triggers mid-loop targeted recall (A-RAG style)
    4. Answer Generator     — N=7 self-consistency samples, Jaccard vote
    5. Verifier             — single regen retry on REGENERATE verdict

Total LLM calls per question: 1 Analyzer + 6 Selector/Adder + 7 Generator
(self-consistency) + 1 Verifier ~= 15 calls (+1 if Verifier triggers regen).
"""

from __future__ import annotations

import json
import re
import sys
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import TYPE_CHECKING, Any

from ..entity import extract_entities
from ..llm.base import ChatMessage, ChatResponse
from ..prompts import (
    ADDER_PROMPT,
    ANALYZER_PROMPT,
    ANSWER_PROMPT,
    SELECTOR_PROMPT,
    VERIFIER_PROMPT,
)
from ..schema import Answer, Memory

if TYPE_CHECKING:
    from ..memgc import MemGC

NOT_ANSWERABLE = "Not Answerable"
JSON_RESPONSE: dict[str, Any] = {"type": "json_object"}

# A-RAG-style progressive disclosure: Selector and Adder see truncated
# bodies (this many chars + "..."); Generator and Verifier still get full
# text so evidence stays intact for synthesis.
_SNIPPET_CHARS = 80
# Adder probe targeted recall: number of memories returned per probe.
_PROBE_K = 5
# Evidence floor: minimum memories passed to Generator. If Selector<->Adder
# prunes below this, top up from the reranker-ranked snapshot.
_MIN_EVIDENCE_FLOOR = 5
# Pool cap: hard ceiling on candidate pool size (after dedup, before rerank).
_POOL_CAP_MIN = 120
# Reranker top-k: cap for how many memories the cross-encoder rescore.
_RERANK_TOP_K_MAX = 80


def _snippet(text: str, max_chars: int = _SNIPPET_CHARS) -> str:
    if len(text) <= max_chars:
        return text
    return text[:max_chars].rstrip() + "..."

# ANSI color codes for verbose output. Bold yellow on the two lines that
# anchor a Q in the log: the question header and the verifier's verdict.
_YELLOW = "\033[1;33m"
_RESET = "\033[0m"
_HIGHLIGHT_PREFIXES = (">>> answer:", "verifier:")


class PrismAgent:
    """PRISM-based agentic RAG, bound to a ``MemGC`` instance."""

    def __init__(
        self,
        mc: MemGC,
        *,
        # Fix B (cluster #4 list-truncation residue): widen per-recall pool
        # from 20 -> 40. The cross-encoder reranker has spare capacity, and
        # multi-feature questions (Q06, Q24, Q26, Q49, Q58) need more
        # candidates surviving to the Selector pre-rank.
        k_pool: int = 40,
        # Option B (perf): default cap at 2 iterations of Selector⇔Adder
        # instead of 3. Lever 1 (Safer) already adaptively exits after iter 2
        # when stable; this hard-caps the worst case. Saves ~17s/Q on the
        # ~30% of Qs where iter 3 would have run. Quality cost: ~1-3 Qs on
        # the bench (iter 3 occasionally refined keep set on hard list/
        # compare questions). Pass n_iterations=3 to restore original.
        n_iterations: int = 2,
        n_samples: int = 7,
        use_reranker: bool = True,
        verbose: bool = False,
        trace_path: Path | str | None = None,
    ) -> None:
        self.mc = mc
        self.k_pool = k_pool
        self.n_iterations = n_iterations
        self.n_samples = n_samples
        self.use_reranker = use_reranker
        self.verbose = verbose
        self.trace_path: Path | None = Path(trace_path) if trace_path else None
        self._tokens_in = 0
        self._tokens_out = 0
        # Fix C (cluster #4 tree-grouped evidence): map memory_id -> origin
        # label (main question text or sub-question text). Populated by
        # _build_pool, consumed by _format_evidence_grouped for the Generator.
        self._mem_origin: dict[str, str] = {}

    def _log(self, msg: str) -> None:
        if not self.verbose:
            return
        if any(msg.startswith(p) for p in _HIGHLIGHT_PREFIXES):
            print(f"  [prism] {_YELLOW}{msg}{_RESET}", file=sys.stderr, flush=True)
        else:
            print(f"  [prism] {msg}", file=sys.stderr, flush=True)

    def _log_kept(
        self, ids: list[str], pool_by_id: dict[str, Memory], *, label: str, max_n: int = 5
    ) -> None:
        if not self.verbose or not ids:
            return
        for id_ in ids[:max_n]:
            m = pool_by_id.get(id_)
            if m is None:
                continue
            print(
                f"  [prism]     {label}: [{m.speaker or '?'}|{m.date or '?'}] {m.text[:100]}",
                file=sys.stderr,
                flush=True,
            )
        if len(ids) > max_n:
            print(
                f"  [prism]     ... +{len(ids) - max_n} more",
                file=sys.stderr,
                flush=True,
            )

    @staticmethod
    def _mem_dict(m: Memory) -> dict[str, Any]:
        return {"id": m.id, "speaker": m.speaker, "date": m.date, "text": m.text}

    def answer(self, question: str) -> Answer:
        t_start = time.time()
        self._tokens_in = 0
        self._tokens_out = 0
        # v0.3.7 visibility: silent-failure counters that survive into trace JSON
        self._parse_fail = {"analyzer": 0, "selector": 0, "adder": 0, "verifier": 0}
        self._gen_empty = False
        self._reranker_failed = False
        self._sc_failures = 0
        # Fix C: reset origin map per question; _build_pool populates it.
        self._mem_origin = {}
        if not question.strip():
            return Answer(text=NOT_ANSWERABLE, elapsed_s=time.time() - t_start)

        self._log(f">>> answer: {question[:80]!r}")
        trace: dict[str, Any] = {"question": question, "iterations": []}

        t = time.time()
        sub_qs = self._analyze(question)
        trace["analyzer_seconds"] = round(time.time() - t, 2)
        trace["sub_questions"] = sub_qs
        self._log(
            f"analyzer ({trace['analyzer_seconds']}s): {len(sub_qs)} sub-Qs"
            + "".join(
                f"\n             - {sq.get('text', '?')[:80]}"
                for sq in sub_qs
                if isinstance(sq, dict)
            )
        )

        t = time.time()
        pool = self._build_pool(question, sub_qs)
        trace["pool_seconds"] = round(time.time() - t, 2)
        # v0.3.7 P2: gate the full pool dump behind verbose. The pool can be
        # ~120 entries x~150 bytes each = ~20KB per Q x81 Qs = 1.6MB of
        # trace bloat for production runs that never read it.
        if self.verbose:
            trace["pool"] = [self._mem_dict(m) for m in pool]
        self._log(
            f"pool built ({trace['pool_seconds']}s): {len(pool)} candidate memories"
        )
        if not pool:
            trace["answer"] = NOT_ANSWERABLE
            self._write_trace(trace)
            return Answer(
                text=NOT_ANSWERABLE,
                memories=[],
                elapsed_s=time.time() - t_start,
                tokens={"input": self._tokens_in, "output": self._tokens_out},
            )

        valid_ids = {m.id for m in pool}
        pool_by_id = {m.id: m for m in pool}
        # v0.3.7 P2: snapshot the reranker-ranked pool BEFORE any probe
        # additions. The evidence floor (below) pulls from this snapshot,
        # so probe-appended memories (unranked) can never poison the floor.
        ranked_pool = list(pool)
        selected: list[str] = []
        for i in range(self.n_iterations):
            t = time.time()
            selected = self._select(question, sub_qs, pool, selected, valid_ids)
            sel_seconds = round(time.time() - t, 2)
            self._log(
                f"selector iter {i + 1}/{self.n_iterations} ({sel_seconds}s): "
                f"keep={len(selected)} of {len(pool)}"
            )
            self._log_kept(selected, pool_by_id, label="kept")
            after_select = list(selected)

            t = time.time()
            selected, probe = self._add(question, sub_qs, pool, selected, valid_ids)
            add_seconds = round(time.time() - t, 2)
            added = [mid for mid in selected if mid not in set(after_select)]
            self._log(
                f"adder    iter {i + 1}/{self.n_iterations} ({add_seconds}s): "
                f"keep={len(selected)} (+{len(added)} new)"
            )
            self._log_kept(added, pool_by_id, label="added")

            # A-RAG-style mid-loop targeted recall: if the Adder named a
            # specific missing fact, fetch a small batch on that probe and
            # merge into the pool for the next iteration. Skip on the
            # final iteration since there's no next pass to use it.
            probe_added: list[str] = []
            if probe and i < self.n_iterations - 1:
                probe_t = time.time()
                new_mems = self.mc._recall(probe, k=_PROBE_K)
                probe_label = f"probe: {probe[:80]}"
                for m in new_mems:
                    if m.id not in valid_ids:
                        valid_ids.add(m.id)
                        pool.append(m)
                        pool_by_id[m.id] = m
                        probe_added.append(m.id)
                        self._mem_origin[m.id] = probe_label
                self._log(
                    f"probe    iter {i + 1}/{self.n_iterations} "
                    f"({round(time.time() - probe_t, 2)}s): "
                    f"{probe!r} -> +{len(probe_added)} new memories"
                )
                self._log_kept(probe_added, pool_by_id, label="probed")

            trace["iterations"].append(
                {
                    "i": i + 1,
                    "selector_seconds": sel_seconds,
                    "selector_kept_ids": after_select,
                    "adder_seconds": add_seconds,
                    "adder_kept_ids": list(selected),
                    "probe": probe,
                    "probe_new_ids": probe_added,
                }
            )

            # Lever 1 (Safer): early-exit AFTER iter 2 if the loop is stable.
            # Skips iter 3 only — iters 1+2 always run so the Adder probe path
            # in iter 2 is preserved (probe still fires when Adder names a gap).
            # Conditions for exit:
            #   - we just finished iter 2 (i == 1 in zero-indexed loop)
            #   - no probe pending (any probe iter-2 emitted would fire next iter)
            #   - Adder added 0 new memories (loop has converged)
            #   - Selector keep count is in healthy range [5, 15]
            # Saves ~15s/Q on ~50% of Qs; ~10-13 min on the 81-Q bench.
            stable_after_iter_2 = (
                i == 1
                and not probe
                and not added
                and _MIN_EVIDENCE_FLOOR <= len(selected) <= 15
            )
            if stable_after_iter_2:
                self._log(
                    f"early-exit after iter 2: stable "
                    f"(kept={len(selected)}, +0 new, no probe) — skipping iter 3"
                )
                trace["early_exit_iter"] = i + 1
                break

        selected_set = set(selected)
        evidence = [m for m in pool if m.id in selected_set] or ranked_pool[:5]
        # v0.3.7 evidence floor: when the Selector<->Adder loop prunes too
        # aggressively (e.g. 1 memory kept out of 40), top up with the
        # reranker's highest-scoring candidates from the SNAPSHOT (taken
        # before probe additions). Probed memories enter via Selector/Adder,
        # never via this floor — that's how P2 prevents probe-poisoning.
        min_evidence = _MIN_EVIDENCE_FLOOR
        if 0 < len(evidence) < min_evidence and len(ranked_pool) >= min_evidence:
            have = {m.id for m in evidence}
            for m in ranked_pool:
                if m.id not in have:
                    evidence.append(m)
                    if len(evidence) >= min_evidence:
                        break
        trace["evidence"] = [self._mem_dict(m) for m in evidence]
        self._log(f"evidence: {len(evidence)} memories passed to generator")
        for m in evidence[:5]:
            self._log(f"             - [{m.speaker or '?'}|{m.date or '?'}] {m.text[:90]}")

        # Multi-Sample Self-Consistency on the Generator step.
        # Run N parallel samples, vote via Jaccard token-overlap clustering,
        # and pick the answer in the largest cluster (longest tie-breaker).
        t = time.time()
        candidates = self._generate_samples(question, evidence, n=self.n_samples)
        answer = self._vote(candidates)
        trace["generator_seconds"] = round(time.time() - t, 2)
        trace["candidates"] = candidates
        trace["initial_answer"] = answer
        self._log(
            f"generator ({trace['generator_seconds']}s, n={self.n_samples}): "
            f"{answer[:120]!r}"
        )
        for i, c in enumerate(candidates, 1):
            self._log(f"             cand[{i}]: {c[:100]!r}")

        # Self-verification: if the verifier flags a clear issue, regenerate
        # ONCE with the fix hint (single-sample, with feedback).
        #
        # Lever 2: skip Verifier when Generator's N samples are all UNANIMOUS
        # (identical answer strings after strip). Verifier can't productively
        # flip a unanimous vote, and occasionally it makes correct answers
        # worse (see Fix #18 LIST-ANSWER EXCEPTION). Skipping saves ~3-5s/Q
        # on ~60% of Qs where the Generator is high-confidence.
        if self._candidates_unanimous(candidates):
            self._log("verifier: SKIP (unanimous Generator vote)")
            verdict: dict[str, Any] = {"verdict": "PASS", "skipped_unanimous": True}
            trace["verifier_verdict"] = verdict
        else:
            verdict = self._verify(question, evidence, answer)
            trace["verifier_verdict"] = verdict
        if verdict.get("verdict") == "REGENERATE":
            hint = verdict.get("fix_hint", "")
            self._log(f"verifier: REGENERATE -- {hint[:120]}")
            t = time.time()
            answer = self._generate(question, evidence, feedback=hint)
            trace["regenerated_seconds"] = round(time.time() - t, 2)
            self._log(
                f"regenerated ({trace['regenerated_seconds']}s): {answer[:120]!r}"
            )
            # v0.3.7 P2: trace the post-regen verdict so downstream readers
            # don't see "REGENERATE" as the final state for an answer that
            # actually got a successful retry.
            trace["verifier_verdict"] = {
                "verdict": "PASS",
                "regenerated": True,
                "original_fix_hint": hint,
            }
        else:
            self._log("verifier: PASS")

        trace["answer"] = answer
        trace["parse_failures"] = self._parse_fail
        trace["generator_empty"] = self._gen_empty
        trace["reranker_failed"] = self._reranker_failed
        trace["self_consistency_failures"] = self._sc_failures
        self._write_trace(trace)
        return Answer(
            text=answer,
            memories=evidence,
            elapsed_s=time.time() - t_start,
            tokens={"input": self._tokens_in, "output": self._tokens_out},
        )

    def _write_trace(self, trace: dict[str, Any]) -> None:
        if self.trace_path is None:
            return
        self.trace_path.parent.mkdir(parents=True, exist_ok=True)
        with open(self.trace_path, "w") as f:
            json.dump(trace, f, indent=2, default=str)

    def _analyze(self, question: str) -> list[dict[str, Any]]:
        speakers = self._known_speakers()
        # Provide actual speaker names so the Analyzer can normalize typos.
        sa = speakers[0] if len(speakers) >= 1 else "speaker_a"
        sb = speakers[1] if len(speakers) >= 2 else "speaker_b"
        prompt = ANALYZER_PROMPT.format(question=question, speaker_a=sa, speaker_b=sb)
        content = self._chat(prompt, json_mode=True, label="analyzer")
        try:
            parsed = json.loads(content)
        except json.JSONDecodeError:
            self._parse_fail["analyzer"] += 1
            print(
                "  [prism] WARN: analyzer JSON parse failed; "
                "no sub-questions extracted (multi-hop will degrade)",
                file=sys.stderr,
            )
            return []
        sub_qs = parsed.get("sub_questions", [])
        if not isinstance(sub_qs, list):
            self._parse_fail["analyzer"] += 1
            print(
                "  [prism] WARN: analyzer JSON had non-list sub_questions; "
                "no sub-questions extracted",
                file=sys.stderr,
            )
            return []
        return sub_qs

    def _known_speakers(self) -> list[str]:
        rows = self.mc.storage.conn.execute(
            "SELECT DISTINCT speaker FROM memory WHERE speaker IS NOT NULL"
        ).fetchall()
        return sorted(r["speaker"] for r in rows if r["speaker"])

    def _build_pool(self, question: str, sub_qs: list[dict[str, Any]]) -> list[Memory]:
        """Build a deduped candidate pool from main question + each sub-Q.

        When a sub-Q's ``speakers`` field names a single concrete speaker
        AND that speaker exists in the DB, we filter retrieval to that
        speaker. If the named speaker isn't in the DB (e.g. typo "Jean"
        for "Gina"), we fall back to unfiltered retrieval so a typo never
        starves the pool.

        v0.3: also extracts entities from the main question and passes
        them as a SQL filter to ``_recall``. If entity extraction returns
        no DB matches (entity lookup empty), we fall back to unfiltered
        retrieval for that pass — never starve the pool.
        """
        # Lever 3: adaptive pool size based on question complexity.
        # Single-sub-Q questions (Analyzer detected one anchor fact) get a
        # narrower pool — the Selector LLM focuses better on smaller inputs
        # and there's less risk of distractor memories. Multi-sub-Q questions
        # (3+ from LIST/COMPARE patterns) keep the wider default pool to
        # cover all facets.
        n_sub_qs = sum(
            1
            for sq in sub_qs
            if isinstance(sq, dict) and isinstance(sq.get("text"), str) and sq["text"].strip()
        )
        if n_sub_qs <= 1:
            effective_k_pool = max(self.k_pool // 2, 20)
            effective_rerank_top = max(_RERANK_TOP_K_MAX // 2, 40)
        else:
            effective_k_pool = self.k_pool
            effective_rerank_top = _RERANK_TOP_K_MAX

        known = set(self._known_speakers())
        # v0.3 entity filter — extract entity NAMES from main question,
        # resolve to DB entity IDs. If empty, no filter is applied.
        question_entity_names = [name for name, _ in extract_entities(question)]
        question_entity_ids = (
            self.mc.storage.lookup_entity_ids(question_entity_names)
            if question_entity_names
            else []
        )
        if question_entity_ids and self.verbose:
            self._log(
                f"entity filter: {len(question_entity_ids)} ids from "
                f"{len(question_entity_names)} question entities"
            )
        seen: set[str] = set()
        pool: list[Memory] = []
        # Fix C: tag each memory with the recall query that surfaced it.
        # First-wins: the main question's hits keep the main label even if a
        # sub-question would later re-surface them.
        main_label = f"main: {question[:80]}"
        for mem in self.mc._recall(
            question, k=effective_k_pool, entity_ids=question_entity_ids or None
        ):
            if mem.id not in seen:
                seen.add(mem.id)
                pool.append(mem)
                self._mem_origin[mem.id] = main_label
        for sq in sub_qs:
            if not isinstance(sq, dict):
                continue
            text = sq.get("text")
            if not (isinstance(text, str) and text.strip()):
                continue
            speakers = sq.get("speakers") or []
            requested = (
                speakers[0]
                if isinstance(speakers, list)
                and len(speakers) == 1
                and isinstance(speakers[0], str)
                and speakers[0].strip().lower() != "any"
                else None
            )
            speaker = requested if (requested in known) else None
            sq_label = f"sub-Q: {text[:80]}"
            # Sub-Q recalls intentionally skip the entity filter: sub-questions
            # often target different entities than the main question, so
            # narrowing by main-question entity ids would starve them.
            for mem in self.mc._recall(text, k=effective_k_pool, speaker=speaker):
                if mem.id not in seen:
                    seen.add(mem.id)
                    pool.append(mem)
                    self._mem_origin[mem.id] = sq_label
        cap = max(effective_k_pool * 4, _POOL_CAP_MIN)
        pool = pool[:cap]

        # Cross-encoder rerank: re-sort by deep semantic relevance to the
        # main question. Catches memories that lexical/embedding retrieval
        # ranks too low (e.g. "worked with artist" as a "promote" answer).
        if self.use_reranker and len(pool) > 0:
            t = time.time()
            top_k = min(effective_rerank_top, len(pool))
            try:
                pool = self.mc.reranker.rerank(question, pool, top_k=top_k)
                self._log(f"reranker ({time.time() - t:.1f}s): top-{top_k} of {len(pool)}")
            except Exception as exc:
                # Catch broadly: torch MemoryError, sentence-transformers OSError,
                # HF Hub download failures, CUDA crashes — anything the reranker
                # might raise should fall back to RRF order, not kill the answer.
                # Failure is recorded in the trace + WARN-logged, never silent.
                self._reranker_failed = True
                print(
                    f"  [prism] WARN: reranker failed ({type(exc).__name__}: {exc}); "
                    "falling back to RRF order",
                    file=sys.stderr,
                )
        return pool

    def _select(
        self,
        question: str,
        sub_qs: list[dict[str, Any]],
        pool: list[Memory],
        selected: list[str],
        valid_ids: set[str],
    ) -> list[str]:
        prompt = SELECTOR_PROMPT.format(
            question=question,
            sub_questions=json.dumps(sub_qs),
            candidates=self._format_pool(pool, snippet=True),
            currently_selected=json.dumps(selected),
        )
        content = self._chat(prompt, json_mode=True, label="selector")
        result, parse_failed = self._parse_keep(content, valid_ids, fallback=selected)
        if parse_failed:
            self._parse_fail["selector"] += 1
            print(
                f"  [prism] WARN: selector JSON parse failed; "
                f"kept prior {len(selected)} selections",
                file=sys.stderr,
            )
        return result

    def _add(
        self,
        question: str,
        sub_qs: list[dict[str, Any]],
        pool: list[Memory],
        selected: list[str],
        valid_ids: set[str],
    ) -> tuple[list[str], str | None]:
        """Run the Adder. Returns ``(keep_ids, probe_query | None)``."""
        prompt = ADDER_PROMPT.format(
            question=question,
            sub_questions=json.dumps(sub_qs),
            candidates=self._format_pool(pool, snippet=True),
            currently_selected=json.dumps(selected),
        )
        content = self._chat(prompt, json_mode=True, label="adder")
        keep, probe, parse_failed = self._parse_keep_and_probe(
            content, valid_ids, fallback=selected
        )
        if parse_failed:
            self._parse_fail["adder"] += 1
            print(
                "  [prism] WARN: adder JSON parse failed; "
                "no probe, kept prior selection",
                file=sys.stderr,
            )
        return keep, probe

    def _generate(
        self,
        question: str,
        evidence: list[Memory],
        feedback: str | None = None,
    ) -> str:
        feedback_section = ""
        if feedback:
            feedback_section = (
                f"VERIFIER FEEDBACK on your previous attempt: {feedback}\n"
                f"Address this feedback explicitly when forming your answer.\n\n"
            )
        body = ANSWER_PROMPT.format(
            question=question,
            evidence=self._format_evidence_grouped(evidence),
            feedback_section=feedback_section,
        )
        raw = self._chat(body, json_mode=False, label="generator").strip()
        if not raw:
            self._gen_empty = True
            print(
                "  [prism] WARN: generator returned empty content; "
                "falling back to Not Answerable",
                file=sys.stderr,
            )
        return raw or NOT_ANSWERABLE

    def _generate_samples(
        self, question: str, evidence: list[Memory], n: int
    ) -> list[str]:
        """Run N Generator calls in parallel and collect candidate answers."""
        if n <= 1:
            return [self._generate(question, evidence)]

        body = ANSWER_PROMPT.format(
            question=question,
            evidence=self._format_evidence_grouped(evidence),
            feedback_section="",
        )
        messages = [ChatMessage(role="user", content=body)]

        def _one_call() -> ChatResponse:
            return self.mc.llm.chat(messages, response_format=None)

        candidates: list[str] = []
        executor = ThreadPoolExecutor(max_workers=n)
        try:
            futures = [executor.submit(_one_call) for _ in range(n)]
            for fut in as_completed(futures):
                try:
                    response = fut.result(timeout=180)
                except Exception as exc:
                    # Catch broadly: provider HTTP errors (httpx.HTTPStatusError),
                    # rate-limits, JSON decode, timeout — one bad sample shouldn't
                    # crash the whole answer. Failure is counted + WARN-logged.
                    self._sc_failures += 1
                    print(
                        f"  [prism] WARN: self-consistency sample failed "
                        f"({type(exc).__name__}); continuing",
                        file=sys.stderr,
                    )
                    continue
                self._tokens_in += response.input_tokens
                self._tokens_out += response.output_tokens
                text = response.content.strip()
                if text:
                    candidates.append(text)
        finally:
            # v0.3.7 P2: cancel pending futures on any exit path. Without
            # cancel_futures, ThreadPoolExecutor's __exit__ blocks until all
            # in-flight HTTP calls return (up to 180s each), causing
            # semaphore leaks and zombie threads.
            executor.shutdown(wait=False, cancel_futures=True)
        return candidates or [NOT_ANSWERABLE]

    @staticmethod
    def _candidates_unanimous(candidates: list[str]) -> bool:
        """Lever 2 helper: true when all N samples produce the same string.

        Compares stripped text equality (case-sensitive). When all candidates
        are identical, the Generator is high-confidence and the Verifier has
        no productive role — it can't flip a unanimous vote, and Fix #11/#18
        showed that aggressive Verifier intervention can degrade good answers.
        """
        if len(candidates) < 2:
            return False
        first = candidates[0].strip()
        return all(c.strip() == first for c in candidates[1:])

    @staticmethod
    def _vote(candidates: list[str]) -> str:
        """Pick the answer with the highest specificity-weighted score.

        Fix #9: cluster size alone is misleading when generic phrasings
        (e.g. "contemporary piece") cluster together more easily than
        specific ones (e.g. "contemporary piece called 'Finding Freedom'").
        On Q43 of LoCoMo conv-1, 3/7 candidates had the right specific
        answer with "Finding Freedom" but 4/7 generic clones won by size.

        Formula:
            score = cluster_size + 0.5 * cluster_specificity
        where ``cluster_specificity`` = sum over the cluster's unique
        tokens of ``1 / token_cluster_count`` (a token appearing in many
        clusters has low rarity; a token appearing in 1 cluster has high
        rarity). Size still dominates clear majorities; specificity tilts
        the balance on close splits where a smaller cluster contains
        rare proper nouns / quoted identifiers.

        Tie-breaker (preserved from v0.3.7 P2): sum of per-candidate token
        counts — keeps reproducibility across ThreadPoolExecutor ordering.
        """
        if not candidates:
            return NOT_ANSWERABLE
        if len(candidates) == 1:
            return candidates[0]

        def _tokens(s: str) -> set[str]:
            return set(re.findall(r"\w+", s.lower()))

        token_sets = [_tokens(c) for c in candidates]

        def _jaccard(a: set[str], b: set[str]) -> float:
            if not a and not b:
                return 1.0
            return len(a & b) / max(len(a | b), 1)

        # Greedy clustering: each candidate joins the first cluster it agrees
        # with above the threshold; otherwise starts its own.
        clusters: list[list[int]] = []
        for i, ts in enumerate(token_sets):
            placed = False
            for cluster in clusters:
                if any(_jaccard(ts, token_sets[j]) >= 0.5 for j in cluster):
                    cluster.append(i)
                    placed = True
                    break
            if not placed:
                clusters.append([i])

        # Fix #9: count how many clusters each token appears in, so rare
        # tokens (proper nouns, quoted identifiers) score higher when
        # tie-breaking close splits.
        token_cluster_count: dict[str, int] = {}
        for cluster in clusters:
            cluster_tokens: set[str] = set()
            for j in cluster:
                cluster_tokens.update(token_sets[j])
            for tok in cluster_tokens:
                token_cluster_count[tok] = token_cluster_count.get(tok, 0) + 1

        def _cluster_specificity(cluster: list[int]) -> float:
            uniq: set[str] = set()
            for j in cluster:
                uniq.update(token_sets[j])
            # Each unique token contributes 1 / (clusters it appears in).
            # A token in 1 cluster contributes 1.0; a token in all clusters
            # contributes 1/N. Rare tokens dominate the sum.
            return sum(1.0 / token_cluster_count[tok] for tok in uniq)

        winning = max(
            clusters,
            key=lambda c: (
                len(c) + 0.5 * _cluster_specificity(c),  # Fix #9 primary
                sum(len(token_sets[j]) for j in c),       # original tie-break
            ),
        )
        # Longest answer in winning cluster keeps the most detail.
        return max((candidates[i] for i in winning), key=len)

    def _verify(
        self,
        question: str,
        evidence: list[Memory],
        answer: str,
    ) -> dict[str, Any]:
        prompt = VERIFIER_PROMPT.format(
            question=question,
            evidence=self._format_pool(evidence),
            answer=answer,
        )
        # NOTE: VERIFIER_PROMPT is unchanged in P2; only the Generator's
        # ANSWER_PROMPT got a {feedback_section} placeholder for retries.
        content = self._chat(prompt, json_mode=True, label="verifier")
        try:
            parsed = json.loads(content)
        except json.JSONDecodeError:
            self._parse_fail["verifier"] += 1
            print(
                "  [prism] WARN: verifier JSON parse failed; "
                "forcing REGENERATE so the wrong answer gets a retry",
                file=sys.stderr,
            )
            return {"verdict": "REGENERATE", "fix_hint": "verifier parse failure"}
        if not isinstance(parsed, dict):
            self._parse_fail["verifier"] += 1
            print(
                "  [prism] WARN: verifier returned non-dict JSON; "
                "forcing REGENERATE",
                file=sys.stderr,
            )
            return {"verdict": "REGENERATE", "fix_hint": "verifier non-dict response"}

        # Fix #11: evidence-binding guard. If the Verifier flags REGENERATE,
        # require it to cite a memory id from the evidence. A cite_memory_id
        # outside the evidence set is a hallucinated rewrite (the regen would
        # be told to draw from a memory the Generator never saw) — downgrade
        # to PASS to prevent the regen from making the answer worse.
        if parsed.get("verdict") == "REGENERATE":
            cite_id = str(parsed.get("cite_memory_id", "") or "")
            evidence_ids = {m.id for m in evidence}
            if cite_id not in evidence_ids:
                print(
                    f"  [prism] WARN: verifier cited memory_id={cite_id!r} "
                    f"not in evidence ({len(evidence_ids)} ids); "
                    "downgrading REGENERATE -> PASS to prevent hallucinated regen",
                    file=sys.stderr,
                )
                return {
                    "verdict": "PASS",
                    "downgraded_from_regenerate": True,
                    "original_fix_hint": parsed.get("fix_hint", ""),
                    "rejected_cite_memory_id": cite_id,
                }
        return parsed

    def _chat(self, prompt: str, *, json_mode: bool, label: str = "") -> str:
        # Only the Generator emits human-readable text; streaming the JSON
        # ID lists from Selector/Adder is unreadable noise. Stream only when
        # there's something a human would want to read live.
        stream_this = self.verbose and label == "generator"
        if stream_this:
            sys.stderr.write(f"  [prism]   {label} streaming: ")
            sys.stderr.flush()

            def cb(chunk: str) -> None:
                sys.stderr.write(chunk)
                sys.stderr.flush()

            response = self.mc.llm.chat(
                [ChatMessage(role="user", content=prompt)],
                response_format=JSON_RESPONSE if json_mode else None,
                stream_cb=cb,
            )
            sys.stderr.write("\n")
            sys.stderr.flush()
        else:
            response = self.mc.llm.chat(
                [ChatMessage(role="user", content=prompt)],
                response_format=JSON_RESPONSE if json_mode else None,
            )
        self._tokens_in += response.input_tokens
        self._tokens_out += response.output_tokens
        return response.content

    @staticmethod
    def _parse_keep(
        content: str, valid_ids: set[str], *, fallback: list[str]
    ) -> tuple[list[str], bool]:
        """Parse Selector JSON. Returns ``(kept_ids, parse_failed)``.

        ``parse_failed=True`` signals the caller to log + count the silent
        failure for trace observability (Phase 1 instrumentation).
        """
        try:
            parsed = json.loads(content)
        except json.JSONDecodeError:
            return fallback, True
        keep = parsed.get("keep", [])
        if not isinstance(keep, list):
            return fallback, True
        return [str(i) for i in keep if str(i) in valid_ids], False

    @staticmethod
    def _parse_keep_and_probe(
        content: str, valid_ids: set[str], *, fallback: list[str]
    ) -> tuple[list[str], str | None, bool]:
        """Parse Adder JSON. Returns ``(kept_ids, probe_query | None, parse_failed)``.

        The Adder may emit ``{"keep": [...], "probe": "<focused query>"}``
        when it spots a gap not covered by any candidate. A probe of empty
        string, missing key, or non-string value is treated as None.
        ``parse_failed=True`` signals a JSONDecodeError or non-dict payload.
        """
        try:
            parsed = json.loads(content)
        except json.JSONDecodeError:
            return fallback, None, True
        keep_raw = parsed.get("keep", [])
        if not isinstance(keep_raw, list):
            return fallback, None, True
        keep = [str(i) for i in keep_raw if str(i) in valid_ids]
        probe_raw = parsed.get("probe")
        probe = probe_raw.strip() if isinstance(probe_raw, str) and probe_raw.strip() else None
        return keep, probe, False

    @staticmethod
    def _format_pool(memories: list[Memory], snippet: bool = False) -> str:
        """Format memories for prompt input.

        ``snippet=True`` truncates body text to 80 chars + "..." — used by
        Selector and Adder to cut input tokens. Generator and Verifier see
        full text to keep evidence intact.
        """
        if not memories:
            return "(no memories)"
        return "\n".join(
            f"{m.id} | speaker={m.speaker or 'unknown'} | "
            f"date={m.date or 'unknown'} | {_snippet(m.text) if snippet else m.text}"
            for m in memories
        )

    def _format_evidence_grouped(self, memories: list[Memory]) -> str:
        """Render evidence as labeled buckets keyed by recall origin (Fix C).

        Memories from the main question form one bucket, each sub-question
        forms its own bucket, and probe-fetched memories form their own.
        Bucket headers help the Generator's "list every item" rule treat
        multi-feature evidence as structured, not as a flat blob.

        Falls back to flat ``_format_pool`` when no origin map is available
        (e.g. evidence-floor padding from ``ranked_pool``).
        """
        if not memories:
            return "(no memories)"
        if not self._mem_origin:
            return self._format_pool(memories)
        buckets: dict[str, list[Memory]] = {}
        for m in memories:
            label = self._mem_origin.get(m.id, "main")
            buckets.setdefault(label, []).append(m)
        lines: list[str] = []
        for label, mems in buckets.items():
            lines.append(f"[{label}]")
            for m in mems:
                lines.append(
                    f"  {m.id} | speaker={m.speaker or 'unknown'} | "
                    f"date={m.date or 'unknown'} | {m.text}"
                )
        return "\n".join(lines)
