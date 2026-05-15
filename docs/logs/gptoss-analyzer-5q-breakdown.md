# Per-Q step breakdown — gpt-oss:20b for Analyzer (5-Q test)

Source: `docs/logs/gptoss-analyzer-5q.log`
Stack: DeepSeek for Selector/Adder/Generator/Verifier, gpt-oss:20b (local Ollama) for Analyzer

**Overall: 5/5 (100%) — all questions correct ✅**

## Q01 (temporal) — CORRECT — 91.3s total

> When Jon has lost his job as a banker?

```
Step                       Where                          Time      % of total
──────────────────────────────────────────────────────────────────────────────
analyzer                   gpt-oss:20b (local Ollama)      15.0s     16.4%
Recall (Step 2)            Pure code                        9.4s     10.3%
selector iter 1            DeepSeek cloud                  18.1s     19.8%
adder iter 1               DeepSeek cloud                  11.7s     12.9%
selector iter 2            DeepSeek cloud                  11.4s     12.5%
adder iter 2               DeepSeek cloud                  24.2s     26.5%
generator                  DeepSeek cloud                   3.9s      4.3%
verifier                   SKIPPED (Lever 2)                0.0s      0.0%
Other (overhead / wait)    —                                0.0s      0.0%
──────────────────────────────────────────────────────────────────────────────
Total                                                      91.3s
```

## Q02 (temporal) — CORRECT — 67.5s total

> When Gina has lost her job at Door Dash?

```
Step                       Where                          Time      % of total
──────────────────────────────────────────────────────────────────────────────
analyzer                   gpt-oss:20b (local Ollama)      10.9s     16.1%
Recall (Step 2)            Pure code                        1.1s      1.6%
selector iter 1            DeepSeek cloud                  23.7s     35.1%
adder iter 1               DeepSeek cloud                  12.4s     18.4%
selector iter 2            DeepSeek cloud                   7.6s     11.2%
adder iter 2               DeepSeek cloud                   8.1s     12.0%
generator                  DeepSeek cloud                   4.2s      6.2%
verifier                   SKIPPED (Lever 2)                0.0s      0.0%
Other (overhead / wait)    —                                0.0s      0.0%
──────────────────────────────────────────────────────────────────────────────
Total                                                      67.5s
```

## Q03 (single-hop) — CORRECT — 113.1s total

> How do Jon and Gina both like to destress?

```
Step                       Where                          Time      % of total
──────────────────────────────────────────────────────────────────────────────
analyzer                   gpt-oss:20b (local Ollama)      26.5s     23.4%
Recall (Step 2)            Pure code                        1.6s      1.4%
selector iter 1            DeepSeek cloud                  12.8s     11.4%
adder iter 1               DeepSeek cloud                  13.1s     11.6%
selector iter 2            DeepSeek cloud                  47.9s     42.3%
adder iter 2               DeepSeek cloud                   9.6s      8.4%
generator                  DeepSeek cloud                   2.3s      2.1%
verifier                   SKIPPED (Lever 2)                0.0s      0.0%
Other (overhead / wait)    —                                0.0s      0.0%
──────────────────────────────────────────────────────────────────────────────
Total                                                     113.1s
```

## Q04 (multi-hop) — CORRECT — 167.3s total

> What do Jon and Gina both have in common?

```
Step                       Where                          Time      % of total
──────────────────────────────────────────────────────────────────────────────
analyzer                   gpt-oss:20b (local Ollama)      20.3s     12.2%
Recall (Step 2)            Pure code                        1.5s      0.9%
selector iter 1            DeepSeek cloud                  11.3s      6.7%
adder iter 1               DeepSeek cloud                  21.0s     12.5%
selector iter 2            DeepSeek cloud                  21.5s     12.9%
adder iter 2               DeepSeek cloud                  21.6s     12.9%
selector iter 3            DeepSeek cloud                  21.3s     12.7%
adder iter 3               DeepSeek cloud                  18.9s     11.3%
generator                  DeepSeek cloud                  30.5s     18.2%
verifier                   SKIPPED (Lever 2)                0.0s      0.0%
Other (overhead / wait)    —                                0.0s      0.0%
──────────────────────────────────────────────────────────────────────────────
Total                                                     167.3s
```

## Q05 (single-hop) — CORRECT — 68.9s total

> Why did Jon decide to start his dance studio?

```
Step                       Where                          Time      % of total
──────────────────────────────────────────────────────────────────────────────
analyzer                   gpt-oss:20b (local Ollama)      13.9s     20.1%
Recall (Step 2)            Pure code                        1.3s      1.9%
selector iter 1            DeepSeek cloud                  13.9s     20.1%
adder iter 1               DeepSeek cloud                  14.2s     20.6%
selector iter 2            DeepSeek cloud                  10.5s     15.2%
adder iter 2               DeepSeek cloud                  10.7s     15.5%
generator                  DeepSeek cloud                   3.4s      4.9%
verifier                   SKIPPED (Lever 2)                0.0s      0.0%
Other (overhead / wait)    —                                1.1s      1.6%
──────────────────────────────────────────────────────────────────────────────
Total                                                      68.9s
```
