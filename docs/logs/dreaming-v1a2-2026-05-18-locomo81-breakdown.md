# Per-Q step breakdown

## Q01 [temporal  ] [CORRECT] — 63.0s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.69s    17.0%
reranker                        1.10s     1.7%
pool built                      1.22s     1.9%
selector iter 1                12.10s    19.2%
adder iter 1                   11.45s    18.2%
selector iter 2                14.53s    23.1%
adder iter 2                    9.42s    15.0%
(other / overhead)              2.49s     4.0%
──────────────────────────────────────────────────
Total                          63.00s
```

## Q02 [temporal  ] [CORRECT] — 94.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        7.03s     7.4%
reranker                        0.60s     0.6%
pool built                      0.71s     0.7%
selector iter 1                29.18s    30.8%
adder iter 1                    8.48s     8.9%
probe iter 1                    0.07s     0.1%
selector iter 2                13.11s    13.8%
adder iter 2                    9.56s    10.1%
probe iter 2                    0.06s     0.1%
selector iter 3                12.35s    13.0%
adder iter 3                   11.01s    11.6%
(other / overhead)              2.64s     2.8%
──────────────────────────────────────────────────
Total                          94.80s
```

## Q03 [single-hop] [CORRECT] — 69.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       12.76s    18.5%
reranker                        0.90s     1.3%
pool built                      1.29s     1.9%
selector iter 1                19.33s    28.0%
adder iter 1                    8.31s    12.0%
selector iter 2                14.96s    21.6%
adder iter 2                    8.08s    11.7%
(other / overhead)              3.47s     5.0%
──────────────────────────────────────────────────
Total                          69.10s
```

## Q04 [multi-hop ] [CORRECT] — 118.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       13.66s    11.5%
reranker                        0.80s     0.7%
pool built                      0.98s     0.8%
selector iter 1                50.43s    42.4%
adder iter 1                   14.88s    12.5%
probe iter 1                    0.08s     0.1%
selector iter 2                16.79s    14.1%
adder iter 2                    9.77s     8.2%
(other / overhead)             11.51s     9.7%
──────────────────────────────────────────────────
Total                         118.90s
```

## Q05 [single-hop] [CORRECT] — 76.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.32s    13.5%
reranker                        0.30s     0.4%
pool built                      0.44s     0.6%
selector iter 1                15.84s    20.7%
adder iter 1                   13.62s    17.8%
selector iter 2                14.21s    18.5%
adder iter 2                   14.45s    18.8%
(other / overhead)              7.52s     9.8%
──────────────────────────────────────────────────
Total                          76.70s
```

## Q06 [multi-hop ] [CORRECT] — 117.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       11.23s     9.5%
reranker                        0.30s     0.3%
pool built                      0.50s     0.4%
selector iter 1                21.11s    17.9%
adder iter 1                   14.77s    12.5%
probe iter 1                    0.08s     0.1%
selector iter 2                14.86s    12.6%
adder iter 2                   14.67s    12.5%
probe iter 2                    0.09s     0.1%
selector iter 3                16.78s    14.3%
adder iter 3                   13.90s    11.8%
(other / overhead)              9.41s     8.0%
──────────────────────────────────────────────────
Total                         117.70s
```

## Q07 [temporal  ] [CORRECT] — 62.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        7.46s    11.9%
reranker                        0.30s     0.5%
pool built                      0.43s     0.7%
selector iter 1                13.49s    21.6%
adder iter 1                    8.66s    13.9%
selector iter 2                24.55s    39.3%
adder iter 2                    4.75s     7.6%
(other / overhead)              2.86s     4.6%
──────────────────────────────────────────────────
Total                          62.50s
```

## Q08 [temporal  ] [CORRECT] — 109.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        9.16s     8.3%
reranker                        0.40s     0.4%
pool built                      0.57s     0.5%
selector iter 1                44.98s    41.0%
adder iter 1                   12.57s    11.4%
selector iter 2                28.20s    25.7%
adder iter 2                   10.67s     9.7%
(other / overhead)              3.25s     3.0%
──────────────────────────────────────────────────
Total                         109.80s
```

## Q09 [temporal  ] [CORRECT] — 66.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        9.66s    14.5%
reranker                        0.30s     0.4%
pool built                      0.42s     0.6%
selector iter 1                25.20s    37.7%
adder iter 1                    6.57s     9.8%
selector iter 2                15.75s    23.6%
adder iter 2                    6.34s     9.5%
(other / overhead)              2.56s     3.8%
──────────────────────────────────────────────────
Total                          66.80s
```

## Q10 [multi-hop ] [WRONG] — 98.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       15.02s    15.2%
reranker                        0.50s     0.5%
pool built                      0.67s     0.7%
selector iter 1                14.21s    14.4%
adder iter 1                   11.15s    11.3%
selector iter 2                13.77s    14.0%
adder iter 2                   12.34s    12.5%
selector iter 3                14.15s    14.3%
adder iter 3                   11.82s    12.0%
(other / overhead)              5.07s     5.1%
──────────────────────────────────────────────────
Total                          98.70s
```

## Q11 [temporal  ] [CORRECT] — 75.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.75s     7.6%
reranker                        0.60s     0.8%
pool built                      0.75s     1.0%
selector iter 1                24.65s    32.5%
adder iter 1                    9.58s    12.6%
selector iter 2                18.22s    24.0%
adder iter 2                   12.42s    16.4%
(other / overhead)              3.93s     5.2%
──────────────────────────────────────────────────
Total                          75.90s
```

## Q12 [temporal  ] [CORRECT] — 116.6s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        6.14s     5.3%
reranker                        0.40s     0.3%
pool built                      0.56s     0.5%
selector iter 1                36.75s    31.5%
adder iter 1                    7.85s     6.7%
probe iter 1                    0.10s     0.1%
selector iter 2                25.86s    22.2%
adder iter 2                    6.86s     5.9%
probe iter 2                    0.07s     0.1%
selector iter 3                22.91s    19.6%
adder iter 3                    6.51s     5.6%
(other / overhead)              2.59s     2.2%
──────────────────────────────────────────────────
Total                         116.60s
```

## Q13 [temporal  ] [CORRECT] — 73.0s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        9.52s    13.0%
reranker                        0.30s     0.4%
pool built                      0.39s     0.5%
selector iter 1                14.66s    20.1%
adder iter 1                    9.11s    12.5%
selector iter 2                25.78s    35.3%
adder iter 2                    8.10s    11.1%
(other / overhead)              5.14s     7.0%
──────────────────────────────────────────────────
Total                          73.00s
```

## Q14 [temporal  ] [CORRECT] — 88.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        4.00s     4.5%
reranker                        0.40s     0.5%
pool built                      0.49s     0.6%
selector iter 1                26.82s    30.3%
adder iter 1                    8.15s     9.2%
selector iter 2                29.76s    33.7%
adder iter 2                    7.98s     9.0%
(other / overhead)             10.80s    12.2%
──────────────────────────────────────────────────
Total                          88.40s
```

## Q15 [temporal  ] [CORRECT] — 182.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        8.77s     4.8%
reranker                        0.30s     0.2%
pool built                      0.43s     0.2%
selector iter 1                57.55s    31.6%
adder iter 1                   16.55s     9.1%
selector iter 2                84.72s    46.5%
adder iter 2                    9.95s     5.5%
(other / overhead)              3.93s     2.2%
──────────────────────────────────────────────────
Total                         182.20s
```

## Q16 [temporal  ] [CORRECT] — 77.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        9.22s    12.0%
reranker                        0.30s     0.4%
pool built                      0.40s     0.5%
selector iter 1                26.51s    34.4%
adder iter 1                    8.14s    10.6%
selector iter 2                24.17s    31.3%
adder iter 2                    5.58s     7.2%
(other / overhead)              2.78s     3.6%
──────────────────────────────────────────────────
Total                          77.10s
```

## Q17 [temporal  ] [CORRECT] — 53.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       11.16s    20.9%
reranker                        0.30s     0.6%
pool built                      0.46s     0.9%
selector iter 1                12.99s    24.3%
adder iter 1                    7.28s    13.6%
selector iter 2                12.42s    23.2%
adder iter 2                    6.01s    11.2%
(other / overhead)              2.88s     5.4%
──────────────────────────────────────────────────
Total                          53.50s
```

## Q18 [multi-hop ] [CORRECT] — 94.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.89s     6.2%
reranker                        0.50s     0.5%
pool built                      0.68s     0.7%
selector iter 1                12.94s    13.7%
adder iter 1                   13.11s    13.8%
probe iter 1                    0.09s     0.1%
selector iter 2                15.84s    16.7%
adder iter 2                   13.47s    14.2%
probe iter 2                    0.08s     0.1%
selector iter 3                13.56s    14.3%
adder iter 3                   11.47s    12.1%
(other / overhead)              7.07s     7.5%
──────────────────────────────────────────────────
Total                          94.70s
```

## Q19 [multi-hop ] [CORRECT] — 129.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       15.68s    12.1%
reranker                        0.60s     0.5%
pool built                      0.72s     0.6%
selector iter 1                13.14s    10.1%
adder iter 1                   26.06s    20.1%
selector iter 2                16.94s    13.1%
adder iter 2                   13.42s    10.3%
probe iter 2                    0.08s     0.1%
selector iter 3                14.33s    11.0%
adder iter 3                   22.75s    17.5%
(other / overhead)              6.08s     4.7%
──────────────────────────────────────────────────
Total                         129.80s
```

## Q20 [temporal  ] [CORRECT] — 82.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       11.30s    13.7%
reranker                        0.50s     0.6%
pool built                      0.63s     0.8%
selector iter 1                27.23s    33.1%
adder iter 1                    6.46s     7.9%
selector iter 2                27.80s    33.8%
adder iter 2                    5.87s     7.1%
(other / overhead)              2.41s     2.9%
──────────────────────────────────────────────────
Total                          82.20s
```

## Q21 [temporal  ] [CORRECT] — 160.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.87s     6.8%
reranker                        0.50s     0.3%
pool built                      0.66s     0.4%
selector iter 1                55.70s    34.7%
adder iter 1                   14.05s     8.7%
probe iter 1                    0.07s     0.0%
selector iter 2                27.05s    16.8%
adder iter 2                    7.92s     4.9%
probe iter 2                    0.08s     0.0%
selector iter 3                29.58s    18.4%
adder iter 3                    9.86s     6.1%
(other / overhead)              4.36s     2.7%
──────────────────────────────────────────────────
Total                         160.70s
```

## Q22 [temporal  ] [CORRECT] — 90.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       11.53s    12.8%
reranker                        0.30s     0.3%
pool built                      0.39s     0.4%
selector iter 1                13.20s    14.6%
adder iter 1                   12.62s    14.0%
probe iter 1                    0.07s     0.1%
selector iter 2                15.23s    16.9%
adder iter 2                   13.21s    14.6%
probe iter 2                    0.08s     0.1%
selector iter 3                12.44s    13.8%
adder iter 3                    6.96s     7.7%
(other / overhead)              4.17s     4.6%
──────────────────────────────────────────────────
Total                          90.20s
```

## Q23 [temporal  ] [CORRECT] — 70.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        7.83s    11.0%
reranker                        0.60s     0.8%
pool built                      0.76s     1.1%
selector iter 1                24.06s    33.9%
adder iter 1                   13.08s    18.4%
selector iter 2                12.10s    17.1%
adder iter 2                    5.70s     8.0%
(other / overhead)              6.77s     9.5%
──────────────────────────────────────────────────
Total                          70.90s
```

## Q24 [multi-hop ] [CORRECT] — 95.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        9.70s    10.2%
reranker                        0.50s     0.5%
pool built                      0.64s     0.7%
selector iter 1                28.64s    30.0%
adder iter 1                   14.73s    15.4%
selector iter 2                15.49s    16.2%
adder iter 2                   13.92s    14.6%
(other / overhead)             11.78s    12.3%
──────────────────────────────────────────────────
Total                          95.40s
```

## Q25 [multi-hop ] [WRONG] — 180.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       13.87s     7.7%
reranker                        0.40s     0.2%
pool built                      0.55s     0.3%
selector iter 1                13.74s     7.6%
adder iter 1                   31.54s    17.5%
selector iter 2                26.48s    14.7%
adder iter 2                   30.22s    16.8%
selector iter 3                20.32s    11.3%
adder iter 3                   31.57s    17.5%
(other / overhead)             11.51s     6.4%
──────────────────────────────────────────────────
Total                         180.20s
```

## Q26 [multi-hop ] [CORRECT] — 103.6s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       14.72s    14.2%
reranker                        0.30s     0.3%
pool built                      0.41s     0.4%
selector iter 1                14.74s    14.2%
adder iter 1                   15.74s    15.2%
selector iter 2                39.62s    38.2%
adder iter 2                   12.43s    12.0%
(other / overhead)              5.64s     5.4%
──────────────────────────────────────────────────
Total                         103.60s
```

## Q27 [temporal  ] [CORRECT] — 78.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       15.05s    19.1%
reranker                        0.30s     0.4%
pool built                      0.39s     0.5%
selector iter 1                14.76s    18.7%
adder iter 1                   15.14s    19.2%
selector iter 2                15.47s    19.6%
adder iter 2                   14.40s    18.3%
(other / overhead)              3.39s     4.3%
──────────────────────────────────────────────────
Total                          78.90s
```

## Q28 [multi-hop ] [CORRECT] — 97.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       15.10s    15.5%
reranker                        0.40s     0.4%
pool built                      0.59s     0.6%
selector iter 1                15.49s    15.9%
adder iter 1                   15.56s    16.0%
selector iter 2                29.47s    30.3%
adder iter 2                   17.53s    18.0%
(other / overhead)              3.26s     3.3%
──────────────────────────────────────────────────
Total                          97.40s
```

## Q29 [temporal  ] [CORRECT] — 103.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        8.46s     8.1%
reranker                        0.30s     0.3%
pool built                      0.39s     0.4%
selector iter 1                12.83s    12.3%
adder iter 1                   13.94s    13.4%
probe iter 1                    0.07s     0.1%
selector iter 2                14.52s    14.0%
adder iter 2                   11.71s    11.3%
probe iter 2                    0.07s     0.1%
selector iter 3                24.98s    24.0%
adder iter 3                   13.24s    12.7%
(other / overhead)              3.39s     3.3%
──────────────────────────────────────────────────
Total                         103.90s
```

## Q30 [multi-hop ] [WRONG] — 98.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.46s    10.6%
reranker                        0.30s     0.3%
pool built                      0.44s     0.4%
selector iter 1                13.66s    13.8%
adder iter 1                   17.19s    17.4%
probe iter 1                    0.09s     0.1%
selector iter 2                14.36s    14.5%
adder iter 2                    9.95s    10.1%
probe iter 2                    0.08s     0.1%
selector iter 3                14.76s    15.0%
adder iter 3                   13.71s    13.9%
(other / overhead)              3.70s     3.7%
──────────────────────────────────────────────────
Total                          98.70s
```

## Q31 [temporal  ] [CORRECT] — 107.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       13.22s    12.3%
reranker                        0.30s     0.3%
pool built                      0.42s     0.4%
selector iter 1                50.71s    47.2%
adder iter 1                   15.08s    14.0%
selector iter 2                14.94s    13.9%
adder iter 2                    9.83s     9.2%
(other / overhead)              2.90s     2.7%
──────────────────────────────────────────────────
Total                         107.40s
```

## Q32 [multi-hop ] [WRONG] — 77.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        7.23s     9.3%
reranker                        0.30s     0.4%
pool built                      0.47s     0.6%
selector iter 1                14.76s    19.0%
adder iter 1                   11.97s    15.4%
selector iter 2                15.18s    19.5%
adder iter 2                   13.42s    17.2%
(other / overhead)             14.47s    18.6%
──────────────────────────────────────────────────
Total                          77.80s
```

## Q33 [temporal  ] [CORRECT] — 97.6s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.75s    11.0%
reranker                        0.50s     0.5%
pool built                      0.66s     0.7%
selector iter 1                36.49s    37.4%
adder iter 1                   15.29s    15.7%
selector iter 2                15.26s    15.6%
adder iter 2                   15.46s    15.8%
(other / overhead)              3.19s     3.3%
──────────────────────────────────────────────────
Total                          97.60s
```

## Q34 [temporal  ] [CORRECT] — 159.0s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       12.09s     7.6%
reranker                        0.30s     0.2%
pool built                      0.44s     0.3%
selector iter 1                37.01s    23.3%
adder iter 1                   23.49s    14.8%
selector iter 2                43.49s    27.4%
adder iter 2                   38.47s    24.2%
(other / overhead)              3.71s     2.3%
──────────────────────────────────────────────────
Total                         159.00s
```

## Q35 [temporal  ] [CORRECT] — 89.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.12s    11.4%
reranker                        0.50s     0.6%
pool built                      0.66s     0.7%
selector iter 1                26.82s    30.1%
adder iter 1                   10.90s    12.2%
selector iter 2                25.03s    28.1%
adder iter 2                   12.49s    14.0%
(other / overhead)              2.58s     2.9%
──────────────────────────────────────────────────
Total                          89.10s
```

## Q36 [temporal  ] [CORRECT] — 58.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.93s    10.1%
reranker                        0.30s     0.5%
pool built                      0.41s     0.7%
selector iter 1                13.19s    22.4%
adder iter 1                   18.78s    31.9%
selector iter 2                12.41s    21.1%
adder iter 2                    4.67s     7.9%
(other / overhead)              3.21s     5.4%
──────────────────────────────────────────────────
Total                          58.90s
```

## Q37 [temporal  ] [CORRECT] — 118.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       12.59s    10.6%
reranker                        0.40s     0.3%
pool built                      0.49s     0.4%
selector iter 1                26.70s    22.6%
adder iter 1                   13.07s    11.0%
selector iter 2                44.41s    37.5%
adder iter 2                   16.22s    13.7%
(other / overhead)              4.52s     3.8%
──────────────────────────────────────────────────
Total                         118.40s
```

## Q38 [temporal  ] [CORRECT] — 82.6s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        9.29s    11.2%
reranker                        0.50s     0.6%
pool built                      0.60s     0.7%
selector iter 1                26.46s    32.0%
adder iter 1                    6.98s     8.5%
selector iter 2                27.52s    33.3%
adder iter 2                    6.53s     7.9%
(other / overhead)              4.72s     5.7%
──────────────────────────────────────────────────
Total                          82.60s
```

## Q39 [temporal  ] [CORRECT] — 94.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       12.00s    12.6%
reranker                        0.60s     0.6%
pool built                      0.67s     0.7%
selector iter 1                34.06s    35.9%
adder iter 1                    8.25s     8.7%
selector iter 2                26.38s    27.8%
adder iter 2                   10.02s    10.6%
(other / overhead)              2.92s     3.1%
──────────────────────────────────────────────────
Total                          94.90s
```

## Q40 [single-hop] [CORRECT] — 56.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        4.22s     7.5%
reranker                        0.40s     0.7%
pool built                      0.55s     1.0%
selector iter 1                11.90s    21.2%
adder iter 1                   12.36s    22.0%
selector iter 2                13.11s    23.3%
adder iter 2                   10.51s    18.7%
(other / overhead)              3.15s     5.6%
──────────────────────────────────────────────────
Total                          56.20s
```

## Q41 [single-hop] [CORRECT] — 72.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       12.06s    16.6%
reranker                        0.30s     0.4%
pool built                      0.43s     0.6%
selector iter 1                15.74s    21.7%
adder iter 1                   10.09s    13.9%
selector iter 2                16.14s    22.3%
adder iter 2                   13.00s    17.9%
(other / overhead)              4.74s     6.5%
──────────────────────────────────────────────────
Total                          72.50s
```

## Q42 [single-hop] [CORRECT] — 62.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.73s    17.1%
reranker                        0.60s     1.0%
pool built                      0.68s     1.1%
selector iter 1                15.27s    24.3%
adder iter 1                   11.10s    17.7%
selector iter 2                12.09s    19.3%
adder iter 2                    7.27s    11.6%
(other / overhead)              5.06s     8.1%
──────────────────────────────────────────────────
Total                          62.80s
```

## Q43 [single-hop] [CORRECT] — 46.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        4.15s     8.9%
reranker                        0.70s     1.5%
pool built                      0.79s     1.7%
selector iter 1                10.07s    21.5%
adder iter 1                    8.13s    17.4%
selector iter 2                10.34s    22.1%
adder iter 2                    6.44s    13.8%
(other / overhead)              6.18s    13.2%
──────────────────────────────────────────────────
Total                          46.80s
```

## Q44 [single-hop] [WRONG] — 84.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        8.84s    10.4%
reranker                        0.30s     0.4%
pool built                      0.42s     0.5%
selector iter 1                26.49s    31.2%
adder iter 1                   19.52s    23.0%
selector iter 2                14.46s    17.0%
adder iter 2                    9.58s    11.3%
(other / overhead)              5.29s     6.2%
──────────────────────────────────────────────────
Total                          84.90s
```

## Q45 [single-hop] [WRONG] — 183.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        8.25s     4.5%
reranker                        0.50s     0.3%
pool built                      0.66s     0.4%
selector iter 1                67.39s    36.8%
adder iter 1                   13.94s     7.6%
selector iter 2                70.29s    38.4%
adder iter 2                   13.64s     7.4%
(other / overhead)              8.43s     4.6%
──────────────────────────────────────────────────
Total                         183.10s
```

## Q46 [single-hop] [CORRECT] — 64.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       15.59s    24.2%
reranker                        0.30s     0.5%
pool built                      0.45s     0.7%
selector iter 1                10.15s    15.8%
adder iter 1                   11.64s    18.1%
selector iter 2                11.28s    17.5%
adder iter 2                   11.80s    18.3%
(other / overhead)              3.19s     5.0%
──────────────────────────────────────────────────
Total                          64.40s
```

## Q47 [single-hop] [CORRECT] — 61.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       14.10s    22.8%
reranker                        0.30s     0.5%
pool built                      0.43s     0.7%
selector iter 1                13.39s    21.6%
adder iter 1                    9.62s    15.5%
selector iter 2                14.90s    24.1%
adder iter 2                    5.61s     9.1%
(other / overhead)              3.55s     5.7%
──────────────────────────────────────────────────
Total                          61.90s
```

## Q48 [single-hop] [CORRECT] — 134.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.60s     4.2%
reranker                        0.40s     0.3%
pool built                      0.55s     0.4%
selector iter 1                44.77s    33.4%
adder iter 1                   24.28s    18.1%
selector iter 2                33.07s    24.7%
adder iter 2                   14.75s    11.0%
(other / overhead)             10.68s     8.0%
──────────────────────────────────────────────────
Total                         134.10s
```

## Q49 [single-hop] [WRONG] — 51.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        6.36s    12.3%
reranker                        0.40s     0.8%
pool built                      0.60s     1.2%
selector iter 1                10.15s    19.6%
adder iter 1                    8.73s    16.9%
selector iter 2                12.26s    23.7%
adder iter 2                    6.87s    13.3%
(other / overhead)              6.33s    12.2%
──────────────────────────────────────────────────
Total                          51.70s
```

## Q50 [single-hop] [CORRECT] — 63.6s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.46s     8.6%
reranker                        0.40s     0.6%
pool built                      0.50s     0.8%
selector iter 1                 7.95s    12.5%
adder iter 1                   16.49s    25.9%
selector iter 2                12.87s    20.2%
adder iter 2                   11.58s    18.2%
(other / overhead)              8.35s    13.1%
──────────────────────────────────────────────────
Total                          63.60s
```

## Q51 [single-hop] [CORRECT] — 106.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       15.13s    14.2%
reranker                        0.50s     0.5%
pool built                      0.61s     0.6%
selector iter 1                24.33s    22.8%
adder iter 1                   25.24s    23.7%
selector iter 2                19.87s    18.7%
adder iter 2                   16.46s    15.5%
(other / overhead)              4.36s     4.1%
──────────────────────────────────────────────────
Total                         106.50s
```

## Q52 [single-hop] [CORRECT] — 75.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        7.66s    10.1%
reranker                        0.40s     0.5%
pool built                      0.58s     0.8%
selector iter 1                15.25s    20.1%
adder iter 1                   13.50s    17.8%
selector iter 2                17.78s    23.5%
adder iter 2                   11.47s    15.2%
(other / overhead)              9.06s    12.0%
──────────────────────────────────────────────────
Total                          75.70s
```

## Q53 [single-hop] [WRONG] — 189.3s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       13.55s     7.2%
reranker                        0.30s     0.2%
pool built                      0.48s     0.3%
selector iter 1                42.30s    22.3%
adder iter 1                   16.80s     8.9%
probe iter 1                    0.06s     0.0%
selector iter 2                44.68s    23.6%
adder iter 2                   16.10s     8.5%
probe iter 2                    0.05s     0.0%
selector iter 3                14.50s     7.7%
adder iter 3                   21.91s    11.6%
(other / overhead)             18.57s     9.8%
──────────────────────────────────────────────────
Total                         189.30s
```

## Q54 [single-hop] [CORRECT] — 112.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        6.68s     6.0%
reranker                        0.50s     0.4%
pool built                      0.64s     0.6%
selector iter 1                16.77s    15.0%
adder iter 1                   10.45s     9.3%
selector iter 2                15.74s    14.0%
adder iter 2                   13.23s    11.8%
selector iter 3                16.83s    15.0%
adder iter 3                   17.87s    15.9%
(other / overhead)             13.39s    11.9%
──────────────────────────────────────────────────
Total                         112.10s
```

## Q55 [single-hop] [CORRECT] — 73.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.73s     7.8%
reranker                        0.50s     0.7%
pool built                      0.70s     1.0%
selector iter 1                15.86s    21.7%
adder iter 1                   15.11s    20.6%
selector iter 2                15.86s    21.7%
adder iter 2                   10.69s    14.6%
(other / overhead)              8.75s    12.0%
──────────────────────────────────────────────────
Total                          73.20s
```

## Q56 [single-hop] [CORRECT] — 40.3s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.38s    13.3%
reranker                        0.50s     1.2%
pool built                      0.59s     1.5%
selector iter 1                 7.19s    17.8%
adder iter 1                    8.17s    20.3%
selector iter 2                 6.49s    16.1%
adder iter 2                    7.88s    19.6%
(other / overhead)              4.10s    10.2%
──────────────────────────────────────────────────
Total                          40.30s
```

## Q57 [single-hop] [WRONG] — 79.6s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       14.02s    17.6%
reranker                        0.50s     0.6%
pool built                      0.68s     0.9%
selector iter 1                18.44s    23.2%
adder iter 1                    7.17s     9.0%
selector iter 2                12.02s    15.1%
adder iter 2                   13.51s    17.0%
(other / overhead)             13.26s    16.7%
──────────────────────────────────────────────────
Total                          79.60s
```

## Q58 [single-hop] [WRONG] — 369.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       28.49s     7.7%
reranker                        7.00s     1.9%
pool built                      7.61s     2.1%
selector iter 1                42.10s    11.4%
adder iter 1                   44.63s    12.1%
(other / overhead)            239.57s    64.9%
──────────────────────────────────────────────────
Total                         369.40s
```

## Q59 [single-hop] [WRONG] — 9.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)              9.10s   100.0%
──────────────────────────────────────────────────
Total                           9.10s
```

## Q60 [single-hop] [WRONG] — 9.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)              9.10s   100.0%
──────────────────────────────────────────────────
Total                           9.10s
```

## Q61 [single-hop] [WRONG] — 9.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)              9.20s   100.0%
──────────────────────────────────────────────────
Total                           9.20s
```

## Q62 [single-hop] [WRONG] — 13.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)             13.80s   100.0%
──────────────────────────────────────────────────
Total                          13.80s
```

## Q63 [single-hop] [WRONG] — 12.4s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)             12.40s   100.0%
──────────────────────────────────────────────────
Total                          12.40s
```

## Q64 [single-hop] [WRONG] — 10.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)             10.90s   100.0%
──────────────────────────────────────────────────
Total                          10.90s
```

## Q65 [single-hop] [WRONG] — 11.0s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)             11.00s   100.0%
──────────────────────────────────────────────────
Total                          11.00s
```

## Q66 [single-hop] [WRONG] — 941.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)            941.90s   100.0%
──────────────────────────────────────────────────
Total                         941.90s
```

## Q67 [single-hop] [WRONG] — 41.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
(other / overhead)             41.20s   100.0%
──────────────────────────────────────────────────
Total                          41.20s
```

## Q68 [single-hop] [CORRECT] — 144.2s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       59.98s    41.6%
reranker                        0.60s     0.4%
pool built                      0.77s     0.5%
selector iter 1                13.62s     9.4%
adder iter 1                   13.13s     9.1%
probe iter 1                    0.06s     0.0%
selector iter 2                14.34s     9.9%
adder iter 2                    7.78s     5.4%
probe iter 2                    0.07s     0.0%
selector iter 3                15.47s    10.7%
adder iter 3                   10.52s     7.3%
(other / overhead)              7.86s     5.5%
──────────────────────────────────────────────────
Total                         144.20s
```

## Q69 [single-hop] [CORRECT] — 59.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       12.12s    20.4%
reranker                        0.30s     0.5%
pool built                      0.39s     0.7%
selector iter 1                12.93s    21.7%
adder iter 1                    9.68s    16.3%
selector iter 2                12.67s    21.3%
adder iter 2                    7.17s    12.1%
(other / overhead)              4.24s     7.1%
──────────────────────────────────────────────────
Total                          59.50s
```

## Q70 [single-hop] [CORRECT] — 90.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       11.68s    12.8%
reranker                        0.30s     0.3%
pool built                      0.41s     0.5%
selector iter 1                14.54s    16.0%
adder iter 1                    8.00s     8.8%
selector iter 2                13.63s    15.0%
adder iter 2                   11.95s    13.1%
selector iter 3                15.58s    17.1%
adder iter 3                   11.59s    12.8%
(other / overhead)              3.22s     3.5%
──────────────────────────────────────────────────
Total                          90.90s
```

## Q71 [single-hop] [CORRECT] — 46.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        5.42s    11.7%
reranker                        0.30s     0.6%
pool built                      0.39s     0.8%
selector iter 1                 8.79s    18.9%
adder iter 1                    7.48s    16.1%
selector iter 2                14.39s    30.9%
adder iter 2                    7.19s    15.5%
(other / overhead)              2.54s     5.5%
──────────────────────────────────────────────────
Total                          46.50s
```

## Q72 [single-hop] [CORRECT] — 124.7s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       13.23s    10.6%
reranker                        0.60s     0.5%
pool built                      0.74s     0.6%
selector iter 1                14.82s    11.9%
adder iter 1                   13.77s    11.0%
probe iter 1                    0.07s     0.1%
selector iter 2                14.11s    11.3%
adder iter 2                   14.42s    11.6%
probe iter 2                    0.06s     0.0%
selector iter 3                21.79s    17.5%
adder iter 3                   23.43s    18.8%
(other / overhead)              7.66s     6.1%
──────────────────────────────────────────────────
Total                         124.70s
```

## Q73 [single-hop] [CORRECT] — 93.6s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       16.69s    17.8%
reranker                        0.30s     0.3%
pool built                      0.42s     0.4%
selector iter 1                15.96s    17.1%
adder iter 1                   13.76s    14.7%
probe iter 1                    0.07s     0.1%
selector iter 2                14.27s    15.2%
adder iter 2                   24.96s    26.7%
(other / overhead)              7.17s     7.7%
──────────────────────────────────────────────────
Total                          93.60s
```

## Q74 [single-hop] [CORRECT] — 183.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.81s     5.9%
reranker                        0.50s     0.3%
pool built                      0.65s     0.4%
selector iter 1                16.16s     8.8%
adder iter 1                  109.91s    59.8%
selector iter 2                24.28s    13.2%
adder iter 2                   13.65s     7.4%
(other / overhead)              7.94s     4.3%
──────────────────────────────────────────────────
Total                         183.90s
```

## Q75 [single-hop] [WRONG] — 140.3s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.10s     7.2%
reranker                        0.30s     0.2%
pool built                      0.43s     0.3%
selector iter 1                37.20s    26.5%
adder iter 1                   16.23s    11.6%
probe iter 1                    0.07s     0.0%
selector iter 2                25.74s    18.3%
adder iter 2                   12.80s     9.1%
probe iter 2                    0.07s     0.0%
selector iter 3                19.16s    13.7%
adder iter 3                   11.64s     8.3%
(other / overhead)              6.56s     4.7%
──────────────────────────────────────────────────
Total                         140.30s
```

## Q76 [single-hop] [CORRECT] — 86.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       15.32s    17.7%
reranker                        0.50s     0.6%
pool built                      0.61s     0.7%
selector iter 1                15.23s    17.6%
adder iter 1                    9.81s    11.3%
selector iter 2                15.20s    17.6%
adder iter 2                   13.59s    15.7%
(other / overhead)             16.24s    18.8%
──────────────────────────────────────────────────
Total                          86.50s
```

## Q77 [single-hop] [CORRECT] — 111.8s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       10.87s     9.7%
reranker                        0.50s     0.4%
pool built                      0.64s     0.6%
selector iter 1                15.38s    13.8%
adder iter 1                   15.70s    14.0%
selector iter 2                18.74s    16.8%
adder iter 2                   14.04s    12.6%
selector iter 3                14.22s    12.7%
adder iter 3                   13.33s    11.9%
(other / overhead)              8.38s     7.5%
──────────────────────────────────────────────────
Total                         111.80s
```

## Q78 [single-hop] [CORRECT] — 56.9s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                        8.40s    14.8%
reranker                        0.50s     0.9%
pool built                      0.60s     1.1%
selector iter 1                13.97s    24.6%
adder iter 1                    8.48s    14.9%
selector iter 2                11.94s    21.0%
adder iter 2                    8.86s    15.6%
(other / overhead)              4.15s     7.3%
──────────────────────────────────────────────────
Total                          56.90s
```

## Q79 [single-hop] [WRONG] — 109.0s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       12.82s    11.8%
reranker                        0.60s     0.6%
pool built                      0.78s     0.7%
selector iter 1                20.52s    18.8%
adder iter 1                   15.82s    14.5%
selector iter 2                16.86s    15.5%
adder iter 2                   15.81s    14.5%
(other / overhead)             25.79s    23.7%
──────────────────────────────────────────────────
Total                         109.00s
```

## Q80 [single-hop] [WRONG] — 141.1s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       14.46s    10.2%
reranker                        0.30s     0.2%
pool built                      0.44s     0.3%
selector iter 1                35.03s    24.8%
adder iter 1                   24.72s    17.5%
selector iter 2                32.04s    22.7%
adder iter 2                   16.88s    12.0%
(other / overhead)             17.23s    12.2%
──────────────────────────────────────────────────
Total                         141.10s
```

## Q81 [single-hop] [CORRECT] — 85.5s total

```
Step                         Time       %     
──────────────────────────────────────────────────
analyzer                       13.76s    16.1%
reranker                        0.40s     0.5%
pool built                      0.54s     0.6%
selector iter 1                16.64s    19.5%
adder iter 1                    6.74s     7.9%
selector iter 2                12.56s    14.7%
adder iter 2                   25.24s    29.5%
(other / overhead)              9.62s    11.3%
──────────────────────────────────────────────────
Total                          85.50s
```
