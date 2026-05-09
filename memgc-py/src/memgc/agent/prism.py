"""PRISM agent loop — agentic RAG for multi-hop QA.

Architecture (from the PRISM paper, arxiv 2510.14278):
    1. Question Analyzer    — decompose into sub-questions
    2. Build candidate pool — recall(question + each sub-question), dedup
    3. Selector ⇔ Adder loop (N=3 iterations)
         Selector keeps high-precision matches.
         Adder recovers bridging memories the Selector dropped.
    4. Answer Generator     — produce the final answer string

Total LLM calls per question: 1 (Analyzer) + 6 (3*Selector + 3*Adder) + 1
(Answer Generator) = 8.
"""

from __future__ import annotations

import json
import sys
import time
from pathlib import Path
from typing import TYPE_CHECKING, Any

from ..llm.base import ChatMessage
from ..schema import Answer, Memory
from .prompts import (
    ADDER_PROMPT,
    ANALYZER_PROMPT,
    ANSWER_PROMPT,
    SELECTOR_PROMPT,
    VERIFIER_PROMPT,
)

if TYPE_CHECKING:
    from ..memgc import MemGC

NOT_ANSWERABLE = "Not Answerable"
JSON_RESPONSE: dict[str, Any] = {"type": "json_object"}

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
        k_pool: int = 20,
        n_iterations: int = 3,
        verbose: bool = False,
        trace_path: Path | str | None = None,
    ) -> None:
        self.mc = mc
        self.k_pool = k_pool
        self.n_iterations = n_iterations
        self.verbose = verbose
        self.trace_path: Path | None = Path(trace_path) if trace_path else None
        self._tokens_in = 0
        self._tokens_out = 0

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
                mode="agentic",
                elapsed_s=time.time() - t_start,
                tokens={"input": self._tokens_in, "output": self._tokens_out},
            )

        valid_ids = {m.id for m in pool}
        pool_by_id = {m.id: m for m in pool}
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
            selected = self._add(question, sub_qs, pool, selected, valid_ids)
            add_seconds = round(time.time() - t, 2)
            added = [i for i in selected if i not in set(after_select)]
            self._log(
                f"adder    iter {i + 1}/{self.n_iterations} ({add_seconds}s): "
                f"keep={len(selected)} (+{len(added)} new)"
            )
            self._log_kept(added, pool_by_id, label="added")

            trace["iterations"].append(
                {
                    "i": i + 1,
                    "selector_seconds": sel_seconds,
                    "selector_kept_ids": after_select,
                    "adder_seconds": add_seconds,
                    "adder_kept_ids": list(selected),
                }
            )

        selected_set = set(selected)
        evidence = [m for m in pool if m.id in selected_set] or pool[:5]
        trace["evidence"] = [self._mem_dict(m) for m in evidence]
        self._log(f"evidence: {len(evidence)} memories passed to generator")
        for m in evidence[:5]:
            self._log(f"             - [{m.speaker or '?'}|{m.date or '?'}] {m.text[:90]}")

        t = time.time()
        answer = self._generate(question, evidence)
        trace["generator_seconds"] = round(time.time() - t, 2)
        trace["initial_answer"] = answer
        self._log(f"generator ({trace['generator_seconds']}s): {answer[:120]!r}")

        # Self-verification: if the verifier flags a clear issue, regenerate
        # ONCE with the fix hint. Conservative — only fires on certain errors.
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
        else:
            self._log("verifier: PASS")

        trace["answer"] = answer
        self._write_trace(trace)
        return Answer(
            text=answer,
            memories=evidence,
            mode="agentic",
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
            return []
        sub_qs = parsed.get("sub_questions", [])
        return sub_qs if isinstance(sub_qs, list) else []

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
        """
        known = set(self._known_speakers())
        seen: set[str] = set()
        pool: list[Memory] = []
        for mem in self.mc._recall(question, k=self.k_pool):
            if mem.id not in seen:
                seen.add(mem.id)
                pool.append(mem)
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
            for mem in self.mc._recall(text, k=self.k_pool, speaker=speaker):
                if mem.id not in seen:
                    seen.add(mem.id)
                    pool.append(mem)
        cap = max(self.k_pool * 4, 120)
        return pool[:cap]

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
            candidates=self._format_pool(pool),
            currently_selected=json.dumps(selected),
        )
        return self._parse_keep(
            self._chat(prompt, json_mode=True, label="selector"),
            valid_ids,
            fallback=selected,
        )

    def _add(
        self,
        question: str,
        sub_qs: list[dict[str, Any]],
        pool: list[Memory],
        selected: list[str],
        valid_ids: set[str],
    ) -> list[str]:
        prompt = ADDER_PROMPT.format(
            question=question,
            sub_questions=json.dumps(sub_qs),
            candidates=self._format_pool(pool),
            currently_selected=json.dumps(selected),
        )
        return self._parse_keep(
            self._chat(prompt, json_mode=True, label="adder"),
            valid_ids,
            fallback=selected,
        )

    def _generate(
        self,
        question: str,
        evidence: list[Memory],
        feedback: str | None = None,
    ) -> str:
        body = ANSWER_PROMPT.format(
            question=question,
            evidence=self._format_pool(evidence),
        )
        if feedback:
            body = (
                f"VERIFIER FEEDBACK: {feedback}\n"
                f"Use this feedback to fix your previous answer.\n\n"
                f"{body}"
            )
        return self._chat(body, json_mode=False, label="generator").strip() or NOT_ANSWERABLE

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
        content = self._chat(prompt, json_mode=True, label="verifier")
        try:
            parsed = json.loads(content)
        except json.JSONDecodeError:
            return {"verdict": "PASS"}
        return parsed if isinstance(parsed, dict) else {"verdict": "PASS"}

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
    def _parse_keep(content: str, valid_ids: set[str], *, fallback: list[str]) -> list[str]:
        try:
            parsed = json.loads(content)
        except json.JSONDecodeError:
            return fallback
        keep = parsed.get("keep", [])
        if not isinstance(keep, list):
            return fallback
        return [str(i) for i in keep if str(i) in valid_ids]

    @staticmethod
    def _format_pool(memories: list[Memory]) -> str:
        if not memories:
            return "(no memories)"
        return "\n".join(
            f"{m.id} | speaker={m.speaker or 'unknown'} | "
            f"date={m.date or 'unknown'} | {m.text}"
            for m in memories
        )
