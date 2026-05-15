// PRISM answer() flow — full walkthrough derived from docs/architecture/FLOW.md
function Flow() {
  const shell = useShell();
  const tocItems = [
    { id: 'overview', label: 'Overview' },
    { id: 'prompt-map', label: 'Prompt-to-step mapping' },
    { id: 'step1', label: 'Step 1 — Analyzer' },
    { id: 'step2', label: 'Step 2 — Recall' },
    { id: 'entities', label: 'Entity extraction', level: 3 },
    { id: 'entity-filter', label: 'Entity filter', level: 3 },
    { id: 'fusion', label: 'Vec + BM25 fusion', level: 3 },
    { id: 'multi', label: 'Multi-recall + dedup', level: 3 },
    { id: 'rerank', label: 'Reranker', level: 3 },
    { id: 'step3', label: 'Step 3 — Selector ⇔ Adder' },
    { id: 'evidence', label: 'What is "evidence"?' },
    { id: 'step4', label: 'Step 4 — Generator (N=7)' },
    { id: 'step5', label: 'Step 5 — Verifier' },
  ];

  const analyzerJson = {
    code: `<span style="color:#7A6E63">// Output of the Analyzer LLM</span>
{
  <span style="color:oklch(0.50 0.14 250)">"sub_questions"</span>: [
    { <span style="color:oklch(0.50 0.14 250)">"text"</span>: <span style="color:oklch(0.55 0.14 30)">"Where did Maria move?"</span>,        <span style="color:oklch(0.50 0.14 250)">"speakers"</span>: [<span style="color:oklch(0.55 0.14 30)">"Maria"</span>], <span style="color:oklch(0.50 0.14 250)">"date_range"</span>: null },
    { <span style="color:oklch(0.50 0.14 250)">"text"</span>: <span style="color:oklch(0.55 0.14 30)">"Where has Maria traveled?"</span>,    <span style="color:oklch(0.50 0.14 250)">"speakers"</span>: [<span style="color:oklch(0.55 0.14 30)">"Maria"</span>], <span style="color:oklch(0.50 0.14 250)">"date_range"</span>: null },
    { <span style="color:oklch(0.50 0.14 250)">"text"</span>: <span style="color:oklch(0.55 0.14 30)">"Where did Maria study?"</span>,       <span style="color:oklch(0.50 0.14 250)">"speakers"</span>: [<span style="color:oklch(0.55 0.14 30)">"Maria"</span>], <span style="color:oklch(0.50 0.14 250)">"date_range"</span>: null }
  ]
}`,
    raw: `{
  "sub_questions": [
    {"text": "Where did Maria move?",        "speakers": ["Maria"], "date_range": null},
    {"text": "Where has Maria traveled?",    "speakers": ["Maria"], "date_range": null},
    {"text": "Where did Maria study?",       "speakers": ["Maria"], "date_range": null}
  ]
}`,
  };

  const entityFilterSql = {
    code: `<span style="color:#7A6E63">-- 2.2  Look up DB entity IDs for the names the question mentioned</span>
<span style="color:oklch(0.50 0.14 250)">SELECT</span> id <span style="color:oklch(0.50 0.14 250)">FROM</span> entity <span style="color:oklch(0.50 0.14 250)">WHERE</span> name <span style="color:oklch(0.50 0.14 250)">IN</span> (<span style="color:oklch(0.55 0.14 30)">'Maria'</span>);

<span style="color:#7A6E63">-- 2.3  Pre-narrow the pool BEFORE vec/BM25 runs</span>
<span style="color:oklch(0.50 0.14 250)">SELECT</span> memory_id <span style="color:oklch(0.50 0.14 250)">FROM</span> memory_entity <span style="color:oklch(0.50 0.14 250)">WHERE</span> entity_id <span style="color:oklch(0.50 0.14 250)">IN</span> (<span style="color:#7A6E63">/* 7 ids */</span>);`,
    raw: `-- 2.2  Look up DB entity IDs for the names the question mentioned
SELECT id FROM entity WHERE name IN ('Maria');

-- 2.3  Pre-narrow the pool BEFORE vec/BM25 runs
SELECT memory_id FROM memory_entity WHERE entity_id IN (/* 7 ids */);`,
  };

  const rrfFormula = {
    code: `<span style="color:#7A6E63"># Reciprocal Rank Fusion (k=60) over the vec and BM25 top-100 lists</span>
score(memory) = 1 / (60 + vec_rank)  +  1 / (60 + bm25_rank)`,
    raw: `# Reciprocal Rank Fusion (k=60) over the vec and BM25 top-100 lists
score(memory) = 1 / (60 + vec_rank)  +  1 / (60 + bm25_rank)`,
  };

  const funnel = {
    code: `recall produces 1000 raw memories
       ↓
2.5 dedup removes duplicates   → 700 unique
       ↓
2.5 cap drops the worst 400    → keeps top 300
       ↓
2.6 reranker scores all 300, sorts best→worst
       ↓
2.6 keeps top 150              ← what Selector reads`,
    raw: `recall produces 1000 raw memories
       ↓
2.5 dedup removes duplicates   → 700 unique
       ↓
2.5 cap drops the worst 400    → keeps top 300
       ↓
2.6 reranker scores all 300, sorts best→worst
       ↓
2.6 keeps top 150              ← what Selector reads`,
  };

  const selectorAdderAscii = {
    code: `┌──────────────────────────────────────────────────────────┐
│  Pool from Step 2.6: 150 memories (already sorted)       │
└─────────────────────────┬────────────────────────────────┘
                          ▼
                   ╔══════════════╗
                   ║   ROUND 1    ║
                   ╚══════╤═══════╝
                          │
            ┌─────────────▼─────────────┐
            │ SELECTOR (LLM)            │
            │ reads all 150 snippets    │
            │ picks ~5 most relevant    │
            └─────────────┬─────────────┘
                          ▼
            ┌───────────────────────────┐
            │ ADDER (LLM)               │
            │ rescues dropped memories  │
            │ AND optionally emits a    │
            │ PROBE → fresh recall call │
            │ adds new mems to pool     │
            └─────────────┬─────────────┘
                          │
                Lever 1: keep set unchanged? → early-exit
                          ▼
                   ╔══════════════╗
                   ║   ROUND 2    ║
                   ╚══════╤═══════╝
                          │
                Selector + Adder again (same shape)
                          ▼
            ┌───────────────────────────┐
            │ FORCE-INCLUDE (pure code) │   NOT an LLM
            │ duration / compare /      │
            │ "what X said" intents     │
            └─────────────┬─────────────┘
                          ▼
            ┌───────────────────────────┐
            │ LIST WIDENING (pure code) │   NOT an LLM
            │ list-Q? top up to 25      │
            │ from reranker pool        │
            └─────────────┬─────────────┘
                          ▼
              evidence = 5-25 memories
              handed to Generator (Step 4)`,
    raw: `Round 1: Selector picks ~5  →  Adder rescues + (optionally) probes
Round 2: Selector + Adder again, only if Round 1's keep set changed (Lever 1)
Then pure-code post-processing: FORCE-INCLUDE + LIST WIDENING
→ evidence = 5-25 memories`,
  };

  const evidenceTrace = {
    code: `<span style="color:#7A6E63">[prism]</span> evidence: 25 memories passed to generator
<span style="color:#7A6E63">[prism]</span>   - [Maria|2023-07-22] had a great experience hiking with her church friends in July 2023
<span style="color:#7A6E63">[prism]</span>   - [Maria|2023-06-12] went camping with friends from church in June 2023
<span style="color:#7A6E63">[prism]</span>   - [Maria|2023-07-17] played a scavenger hunt at the church-friends picnic...
<span style="color:#7A6E63">[prism]</span>   - [Maria|2023-08-05] took up community work with friends from church...
<span style="color:#7A6E63">[prism]</span>   ... (21 more)`,
    raw: `[prism] evidence: 25 memories passed to generator
[prism]   - [Maria|2023-07-22] had a great experience hiking with her church friends in July 2023
[prism]   - [Maria|2023-06-12] went camping with friends from church in June 2023
[prism]   - [Maria|2023-07-17] played a scavenger hunt at the church-friends picnic...
[prism]   - [Maria|2023-08-05] took up community work with friends from church...
[prism]   ... (21 more)`,
  };

  const generatorAscii = {
    code: `Evidence (5-25 memories) + question + answer.md
                       ↓
   ╔══════════════════════════════════════════╗
   ║  Same LLM call x7 in PARALLEL  (N=7)     ║
   ╚══════════════════════════════════════════╝
                       ↓
   cand 1   cand 2   cand 3   cand 4   cand 5   cand 6   cand 7
        \\______ Vote (Python, no LLM) ______/
                       ↓
              cluster by Jaccard ≥ 0.5
              winning cluster = biggest
              final answer = longest in winner`,
    raw: `Evidence (5-25 memories) + question + answer.md
                       ↓
   Same LLM call x7 in PARALLEL  (N=7 self-consistency)
                       ↓
   7 candidate answers
                       ↓
   Vote (Python, no LLM): cluster by Jaccard ≥ 0.5
                          winning cluster = biggest
                          final answer = longest in winner`,
  };

  const verifierFlow = {
    code: `Vote picked final answer
              ↓
   VERIFIER (LLM, sometimes skipped)
   reads: question + evidence + final answer
   checks ~9 failure modes
              ↓
   ┌────────────┬─────────────┐
   ▼            ▼             ▼
 PASS       REGENERATE     SKIPPED  (Lever 2: 7/7 unanimous)
   │            │             │
   │       Generator +1       │
   │       with fix_hint      │
   ▼            ▼             ▼
            return Answer`,
    raw: `Vote → Verifier → PASS / REGENERATE (+1 Generator call) / SKIPPED (Lever 2 — 7/7 unanimous)`,
  };

  return (
    <div className="app">
      <Topbar section="docs" theme={shell.theme} setTheme={shell.setTheme} onSearch={() => shell.setSearchOpen(true)} onMenuToggle={() => shell.setMobileMenuOpen(true)} />
      <div className="main">
        <Sidebar activeId="flow" mobileOpen={shell.mobileMenuOpen} onMobileClose={() => shell.setMobileMenuOpen(false)} />
        <article className="content">
          <div className="crumbs">
            <a href="index.html">Docs</a>
            <span className="sep">/</span>
            <span>Concepts</span>
            <span className="sep">/</span>
            <span>PRISM answer() flow</span>
          </div>

          <div className="eyebrow">Concepts · Architecture</div>
          <h1 className="h1">The PRISM <em>answer()</em> flow.</h1>
          <p className="lede">
            Most memory libraries return memories. <code>mc.answer(question)</code> returns
            an <em>answer</em>. Underneath, a five-step agentic loop decomposes the
            question, narrows the pool with an entity filter, picks evidence via two
            adversarial LLMs (one cutter, one safety net), drafts seven candidate answers
            in parallel, votes, then verifies — so you get synthesized text{' '}
            <em>plus</em> the evidence that justifies it. Cost:{' '}
            <strong>10-13 LLM calls per question</strong> (+1 on regenerate). The price of
            being best-in-world for the category.
          </p>

          <div style={{display:'flex', gap:10, marginBottom:36, flexWrap:'wrap'}}>
            <span className="tag-pill"><Icon name="zap" size={12} stroke={2}/> 10-13 LLM calls</span>
            <span className="tag-pill"><Icon name="cpu" size={12} stroke={2}/> Entity-filtered recall</span>
            <span className="tag-pill"><Icon name="sparkle" size={12} stroke={2}/> N=7 self-consistency</span>
            <span className="tag-pill"><Icon name="shield" size={12} stroke={2}/> Verifier guard</span>
          </div>

          <h2 id="overview" className="h2">Overview</h2>
          <p>
            One method, one pipeline, no branching. <code>answer()</code> always runs the
            full PRISM loop — there is no fast path. Every question pays the same shape, and
            every tuning knob lives inside that one shape. The five steps:
          </p>
          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>Step</th>
                  <th style={{padding:'10px 14px'}}>What it does</th>
                  <th style={{padding:'10px 14px', textAlign:'right'}}>LLM calls</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13}}>
                {[
                  ['1. Analyzer',          'Split the question into sub-Qs (typically 1-5)',                         '1'],
                  ['2. Recall',            'Entity filter → vec + BM25 → multi-recall + dedup → reranker',          '0'],
                  ['3. Selector ⇔ Adder',  'Two LLMs pick 5-25 memories from the 150-pool, with optional probe',    '2-4'],
                  ['4. Generator',         'Same prompt run 7× in parallel; vote picks the winner',                  '7'],
                  ['5. Verifier',          'Check answer vs ~9 failure modes; PASS / REGENERATE / SKIPPED',          '0-1'],
                ].map(([s, what, calls]) => (
                  <tr key={s} style={{borderBottom:'1px solid var(--line)'}}>
                    <td style={{padding:'10px 14px 10px 0', fontWeight:600}}>{s}</td>
                    <td style={{padding:'10px 14px'}}>{what}</td>
                    <td style={{padding:'10px 14px', textAlign:'right', fontFamily:'var(--font-mono)'}}>{calls}</td>
                  </tr>
                ))}
                <tr style={{borderTop:'2px solid var(--line-2)', background:'var(--accent-soft)'}}>
                  <td style={{padding:'10px 14px 10px 0', fontWeight:700, color:'var(--accent-ink)'}}>Total</td>
                  <td style={{padding:'10px 14px', color:'var(--accent-ink)'}}>+1 on regenerate</td>
                  <td style={{padding:'10px 14px', textAlign:'right', fontFamily:'var(--font-mono)', fontWeight:700, color:'var(--accent-ink)'}}>10-13</td>
                </tr>
              </tbody>
            </table>
          </figure>

          <h2 id="prompt-map" className="h2">Prompt-to-step mapping</h2>
          <p>
            All prompts live in <code>memgc-py/src/memgc/prompts/</code>. The five steps in{' '}
            <code>answer()</code> use these files:
          </p>
          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>Step</th>
                  <th style={{padding:'10px 14px'}}>Prompt file</th>
                  <th style={{padding:'10px 14px'}}>Used by</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13, fontFamily:'var(--font-mono)'}}>
                {[
                  ['1. Analyzer',           'analyzer.md',                'LLM — splits question'],
                  ['2. Recall',             '—',                          'No LLM — embedder + SQL + reranker'],
                  ['3. Selector ⇔ Adder',   'selector.md + adder.md',     'LLM — picks evidence'],
                  ['4. Generator',          'answer.md',                  'LLM — writes the answer'],
                  ['5. Verifier',           'verifier.md',                'LLM — checks the answer'],
                ].map(([s, f, who]) => (
                  <tr key={s} style={{borderBottom:'1px solid var(--line)'}}>
                    <td style={{padding:'10px 14px 10px 0'}}>{s}</td>
                    <td style={{padding:'10px 14px'}}>{f}</td>
                    <td style={{padding:'10px 14px', color:'var(--ink-2)', fontFamily:'var(--font-sans)'}}>{who}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <figcaption style={{marginTop:14, fontSize:12.5, color:'var(--ink-3)', fontStyle:'italic', fontFamily:'var(--font-serif)', textAlign:'center'}}>
              <code>extract.md</code>, <code>consolidate.md</code>, and <code>rerank.md</code> exist too but are used by other public methods — not by <code>answer()</code>.
            </figcaption>
          </figure>

          <h2 id="step1" className="h2">Step 1 — Analyzer <span style={{fontFamily:'var(--font-mono)', fontSize:14, color:'var(--ink-3)'}}>( LLM = 1 )</span></h2>
          <p>
            The Analyzer reads the user's question once and decides{' '}
            <em>how to split it</em>: how many sub-questions, what each one says, which
            speaker to focus on, and what date range (if any) to filter by. The output is
            structured JSON:
          </p>
          <CodeBlock filename="analyzer.md output" code={analyzerJson.code} raw={analyzerJson.raw} />
          <p>
            <strong>Cost:</strong> 1 LLM call, ~4-10s. Used to drive multi-recall in Step 2 —
            each sub-Q gets its own retrieval pass, so distinct angles on the same question
            each get their own top-100.
          </p>

          <h2 id="step2" className="h2">Step 2 — Recall <span style={{fontFamily:'var(--font-mono)', fontSize:14, color:'var(--ink-3)'}}>( LLM = 0 )</span></h2>
          <p>
            Pure retrieval — no LLM. Run once per question and once per sub-Q, results merged
            and deduped. Six sub-steps inside the recall pass.
          </p>

          <h3 id="entities" className="h3">2.1 — Entity extraction (regex, no LLM)</h3>
          <p>
            Run <code>entity.extract_entities()</code> on the question text. About 150 lines
            of regex at <code>src/memgc/entity.py</code>. Five entity types qualify:
          </p>
          <ul>
            <li><strong>Capitalized name</strong> — <code>Maria</code>, <code>John</code></li>
            <li><strong>Capitalized multi-word</strong> — <code>New York</code>, <code>Marley Flooring</code></li>
            <li><strong>Quoted text</strong> — <code>"Let's live it up"</code></li>
            <li><strong>Lowercase noun compound</strong> — <code>online clothing store</code>, <code>dance competition</code> (head must be in the ~60-head allowlist)</li>
            <li><strong>Style terms</strong> — <code>contemporary</code>, <code>ballet</code>, <code>vintage</code> (~40-word allowlist)</li>
          </ul>
          <p>
            <strong>Rejected entirely:</strong> generic capitalized words (<code>Yes</code>,{' '}
            <code>Monday</code>), pronouns, modals/aux verbs (<code>Has</code>,{' '}
            <code>Could</code>), generic nouns (<code>thing</code>, <code>stuff</code>).
          </p>
          <p>
            For <em>"What activities has Maria done with her church friends?"</em> the
            extractor keeps <code>Maria</code> only — <code>activities</code>,{' '}
            <code>church</code>, <code>friends</code> are dropped as low-value. Cost: pure
            regex, ~1 ms.
          </p>

          <h3 id="entity-filter" className="h3">2.2 + 2.3 — Entity filter (SQL pre-narrow)</h3>
          <p>
            Resolve each name to <code>entity_id</code>s, then pre-narrow the candidate pool
            using <code>memory_entity</code> before vec/BM25 runs. A single name can resolve
            to multiple ids (e.g. <code>Maria</code> → 7 rows including <em>Maria</em>,{' '}
            <em>Maria S.</em>, <em>Mar</em>).
          </p>
          <CodeBlock filename="entity filter SQL" code={entityFilterSql.code} raw={entityFilterSql.raw} />
          <p>
            Drops the search universe from "all memories" to typically a few hundred. Cost: 2
            SQL queries, ~15 ms total. Trace line example:{' '}
            <code>entity filter: 7 ids from 1 question entities</code>.
          </p>

          <h3 id="fusion" className="h3">2.4 — Vec + BM25 fusion (RRF, k=60)</h3>
          <p>
            Two parallel searches over the entity-filtered set, then merged by Reciprocal
            Rank Fusion.
          </p>
          <ul>
            <li><strong>Vec KNN</strong> — <code>sqlite-vec</code> on the 1024-d <code>bge-m3</code> embedding of the question. Top 100.</li>
            <li><strong>BM25</strong> — <code>FTS5</code> keyword search. Top 100.</li>
            <li><strong>RRF</strong> — merges the two top-100 lists. Memories ranking high in either list survive; appearing in both gives a boost.</li>
          </ul>
          <CodeBlock filename="rrf k=60" code={rrfFormula.code} raw={rrfFormula.raw} />
          <Callout type="note" title="Why both?">
            Pure vec misses exact-keyword matches when the embedder is weak; pure BM25 misses
            synonyms (the <em>"martial arts → kickboxing"</em> problem). Together they cover
            each other's blind spots.
          </Callout>
          <p>Cost: 2 SQL queries + 1 embedder call (<code>bge-m3</code> local, ~50 ms). Zero LLM cost.</p>

          <h3 id="multi" className="h3">2.5 — Multi-recall + dedup</h3>
          <p>
            Repeat steps 2.1–2.4 once per question (main + each sub-Q). For{' '}
            <em>"What activities has Maria done with her church friends?"</em>, the Analyzer
            produces 4 sub-Qs, so recall runs 5 times — main Q plus 4 sub-Qs — yielding ~500
            raw memories before dedup.
          </p>
          <p>
            Most sub-Qs find overlapping memories (Maria's hiking memory shows up in main,
            sub-Q 1, sub-Q 2…). Dedup keeps each memory once even when it appears in 5 lists.
            Typical post-dedup pool: <strong>~150 unique memories</strong>, capped at 300.
            Cost: ~70 ms per recall call × 5 ≈ ~350 ms. Still no LLM.
          </p>
          <Callout type="info" title="Why run sub-Qs separately?">
            Each sub-Q is a different angle on the same question. Sub-Q "Where did Maria
            travel" finds travel memories the main Q might rank lower; sub-Q "What store"
            finds shopping memories. Running them separately gives each angle its own
            top-100, so no facet is missed.
          </Callout>

          <h3 id="rerank" className="h3">2.6 — Reranker (cross-encoder)</h3>
          <p>
            The <code>bge-reranker-v2-m3</code> cross-encoder scores every{' '}
            <code>(question, memory)</code> pair and sorts best→worst. Keeps top{' '}
            <strong>150</strong>.
          </p>
          <CodeBlock filename="the full recall funnel" code={funnel.code} raw={funnel.raw} />
          <p>
            Trace line examples: <code>reranker (1.2s): top-150 of 150</code> (pure reorder)
            or <code>reranker (1.6s): top-150 of 280</code> (dropped 130 worst). Cost: ~200-500
            ms (local model). Not an LLM.
          </p>

          <h2 id="step3" className="h2">Step 3 — Selector ⇔ Adder <span style={{fontFamily:'var(--font-mono)', fontSize:14, color:'var(--ink-3)'}}>( LLM = 2-4 )</span></h2>
          <p>
            Adversarial LLM loop that picks <strong>5-25 memories</strong> from the 150-pool.
            Two roles:
          </p>
          <ul>
            <li><strong>Selector</strong> — the cutter. Aggressive — defaults to REMOVE. Picks ~5 most relevant.</li>
            <li><strong>Adder</strong> — the safety net. Conservative — defaults to KEEP. Rescues memories Selector dropped and can emit a fresh probe query.</li>
          </ul>
          <CodeBlock filename="selector ⇔ adder loop" code={selectorAdderAscii.code} raw={selectorAdderAscii.raw} />
          <p>
            Adder grows the keep set two ways: (a) <strong>rescue</strong> — restore a memory
            Selector dropped, or (b) <strong>probe</strong> — emit a fresh search query that
            triggers another recall call; new memories land in the pool for Round 2's
            Selector.
          </p>
          <Callout type="note" title="FORCE-INCLUDE and LIST WIDENING are pure code">
            Both post-processing steps run AFTER the LLM loop, not inside it. They use
            deterministic intent rules to inject critical memories: a duration question
            force-includes the earliest "decided" memory; a list-Q (martial arts / desserts /
            etc.) tops up to 25 from the reranker pool.
          </Callout>
          <p>
            Round 1: Selector + Adder = 2 calls. Round 2 (if Lever 1 doesn't early-exit):
            Selector + Adder = 2 more. <strong>Total: 2-4 LLM calls.</strong>
          </p>

          <h2 id="evidence" className="h2">What is "evidence"?</h2>
          <p>
            Evidence is the 5-25 memories that the Selector ⇔ Adder loop finalized, handed to
            the Generator as the input it writes the answer from. The Generator's prompt
            says: <em>"Answer the question using ONLY the supporting memories below."</em>{' '}
            Anything the Generator says must be backed by something in the evidence; if it
            invents a fact, the Verifier catches it.
          </p>
          <CodeBlock filename="trace excerpt" code={evidenceTrace.code} raw={evidenceTrace.raw} />
          <p>
            In code it's literally a variable called <code>evidence</code> in{' '}
            <code>src/memgc/agent/prism.py</code>, typed as <code>list[Memory]</code>. It's
            also returned to the caller via <code>answer.memories</code> so you can see what
            backed the answer.
          </p>

          <h2 id="step4" className="h2">Step 4 — Generator <span style={{fontFamily:'var(--font-mono)', fontSize:14, color:'var(--ink-3)'}}>( LLM = 7 )</span></h2>
          <p>
            Run the same LLM call 7 times in <strong>parallel</strong>, then vote on the
            best — N=7 self-consistency.
          </p>
          <CodeBlock filename="generator + vote" code={generatorAscii.code} raw={generatorAscii.raw} />

          <h3 className="h3">Generator vs Vote — two separate steps</h3>
          <p>
            The Generator <em>writes</em> 7 candidates. The Vote <em>picks</em> one. Vote is
            plain Python: group candidates by Jaccard token overlap (≥0.5 = same cluster),
            winning cluster is the biggest one, final answer is the longest in that cluster.
            No LLM in the vote.
          </p>
          <Callout type="info" title="Why 7 parallel calls?">
            LLMs are slightly non-deterministic. One call might miss an item; another might
            add one too many. By running 7 and voting:
            <ul style={{marginTop:8, marginBottom:0}}>
              <li><strong>7/7 unanimous</strong> → very high confidence → Lever 2 skips the Verifier (saves ~6s)</li>
              <li><strong>5-6/7 agree</strong> → medium confidence → Verifier checks the winner</li>
              <li><strong>3-4/7 split</strong> → genuinely ambiguous → Verifier is essential</li>
            </ul>
          </Callout>
          <p>
            <strong>Cost:</strong> 7 LLM calls per question, but they run in parallel — wall
            time ≈ one call's latency, ~4-8s. Token cost: ~30K shared input × 1 (same prompt
            for all 7) + 7 × ~500 output ≈ 33K total per Q. Prompt:{' '}
            <code>src/memgc/prompts/answer.md</code>. Voting logic: <code>_vote()</code> in{' '}
            <code>prism.py</code>.
          </p>

          <h2 id="step5" className="h2">Step 5 — Verifier <span style={{fontFamily:'var(--font-mono)', fontSize:14, color:'var(--ink-3)'}}>( LLM = 0-1 )</span></h2>
          <p>
            The safety net. Reads <code>question + evidence + final answer</code> and checks
            against ~9 failure modes. Three outcomes: PASS, REGENERATE (+1 Generator call
            with a fix-hint), or SKIPPED (Lever 2 — 7/7 unanimous trusted).
          </p>
          <CodeBlock filename="verifier flow" code={verifierFlow.code} raw={verifierFlow.raw} />
          <p>What it checks, from <code>verifier.md</code>:</p>
          <figure style={{margin:'16px 0 32px', padding:'24px 28px', background:'var(--bg-elev)', border:'1px solid var(--line)', borderRadius:12}}>
            <table style={{width:'100%', borderCollapse:'collapse', fontSize:14}}>
              <thead>
                <tr style={{borderBottom:'1px solid var(--line-2)', color:'var(--ink-3)', textAlign:'left'}}>
                  <th style={{padding:'10px 14px 10px 0'}}>Failure mode</th>
                  <th style={{padding:'10px 14px'}}>What it catches</th>
                </tr>
              </thead>
              <tbody style={{fontSize:13}}>
                {[
                  ['TRUNCATED',           'Answer dropped items from a list'],
                  ['FORMAT MISMATCH',     'Wrong shape (gave a date when the question wanted a name)'],
                  ['DATE MATH ERROR',     '"How long" question with wrong duration math'],
                  ['WRONG EVIDENCE',      'Answer cites a memory that doesn\'t say what\'s claimed'],
                  ['ABSTRACT THEME',      'Answer is generic ("share a passion") when gold needs concrete event'],
                  ['RELATIVE_TIME_LEAK',  'Answer says "yesterday" / "last week" instead of resolved date'],
                  ['OVER_SPECIFIED_DATE', 'Answer gives May 16 when memory only said "May"'],
                  ['PARAPHRASE_BLOAT',    'Answer adds words not supported by evidence'],
                  ['LIST_TRUNCATION',     'List answer is too short'],
                ].map(([mode, what]) => (
                  <tr key={mode} style={{borderBottom:'1px solid var(--line)'}}>
                    <td style={{padding:'10px 14px 10px 0', fontFamily:'var(--font-mono)', fontWeight:600, color:'var(--accent-ink)'}}>{mode}</td>
                    <td style={{padding:'10px 14px'}}>{what}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </figure>
          <Callout type="note" title="The teacher analogy">
            Verifier is the teacher who reads your final report before you turn it in. If it
            looks good → "submit". Something missing → "rewrite this part using this hint".
            If 7 friends already agreed unanimously → teacher trusts the group and skips
            reading.
          </Callout>
          <p>
            <strong>Cost:</strong> 0-1 LLM calls (+1 on regenerate). Prompt:{' '}
            <code>src/memgc/prompts/verifier.md</code>.
          </p>

          <Feedback />
          <PageFoot
            prev={{ label: 'Introduction', href: 'index.html' }}
            next={{ label: 'LoCoMo benchmark', href: 'locomo.html' }}
          />
        </article>
        <TOC items={tocItems} />
      </div>
      <SearchOverlay open={shell.searchOpen} onClose={() => shell.setSearchOpen(false)} />
      <TweaksPanel visible={shell.tweaksVisible} theme={shell.theme} setTheme={shell.setTheme} />
    </div>
  );
}
ReactDOM.createRoot(document.getElementById('root')).render(<Flow />);
