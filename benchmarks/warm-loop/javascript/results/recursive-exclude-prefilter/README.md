# Recursive glob exclusion prefilter

The unpublished optimized comparison uses `00c5acba1499ea25c05d239463a8700c8c93f96e` with and without the archived `candidate.patch`. Both binaries used `CARGO_PROFILE_RELEASE_DEBUG=0 mise exec -- cargo build --locked --release -p struo-cli -j 6`.

[Jest’s Haste crawler](https://github.com/jestjs/jest/blob/202dd8a14777c270607c2416bd5034c3c0abc984/packages/jest-haste-map/src/lib/buildIgnoreMatcher.ts) can ignore `node_modules` during discovery when it is not configured to retain all files. [Vitest’s project discovery](https://github.com/vitest-dev/vitest/blob/9bd8d464e6328c567c2dbcd8fdd977d57a9425c2/packages/vitest/src/node/project.ts) uses test include/exclude globs and retains its test-file list in the project. Neither discovery path substitutes for the installed dependency selection Struo needs to invalidate test results. The candidate still expands dependencies freshly, but skips recursive exclusion comparisons when the path lacks a required literal. The same glob matcher still decides every possible match; the JavaScript rules and filesystem checks are unchanged.

| Scenario | Baseline | Candidate | Native | Paired delta | Losses vs baseline / native |
| --- | ---: | ---: | ---: | ---: | ---: |
| Jest edit | 838.6 / 845.4 | 815.4 / 833.9 | 185.3 / 187.7 | −21.4 | 0 / 20 |
| Jest unchanged | 603.2 / 610.2 | 579.8 / 593.2 | 183.8 / 186.6 | −22.3 | 0 / 20 |
| Vitest edit | 822.7 / 837.9 | 800.0 / 815.3 | 234.6 / 240.4 | −23.5 | 0 / 20 |
| Vitest unchanged | 568.0 / 577.1 | 547.2 / 557.2 | 233.4 / 239.1 | −20.6 | 0 / 20 |

Times are median / exploratory nearest-rank p95 in milliseconds, with 20 rounds per scenario. The paired delta is the median of candidate minus baseline. The fixture pins Jest 30.5.2 and Vitest 4.1.11 and exercises 64 cases per runner. `run.mjs … 20 --cli-only` checks native and normalized reports, adapter equality, and edit misses and unchanged hits. Native does not create a portable manifest and reruns all cases on unchanged input.

In a separate traced 15-pair Jest experiment, dependency expansion across four fresh passes fell from 125.3 to 106.4 ms (−18.9 ms paired, no losses) while wall time fell from 608.6 to 588.4 ms (−20.5 ms paired, no losses). The portable fingerprint matched every time. The test-first path-set fixture compares the candidate against the unfiltered matcher and covers empty globstar prefixes, suffixes, classes, escaped brackets, literal braces, case, and Unicode; a separate matcher control covers synthetic descendants and Windows separator spellings. This comparison ran on Linux, not Windows.

[Raw evidence](raw.tar.gz) includes source and binary pins, the exact diff, command outputs, samples, traces, comparison harness, and verification logs. Timings describe the pinned candidate, not the later rebased shipping head.
