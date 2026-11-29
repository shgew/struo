# Native CMake discovery environment fingerprint

Pinned zlib 1.3.1, Linux x86-64 orb, CMake 4.5.0, Ninja 1.13.2 and GCC 13.3.0. Both Struo executables were built with `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli -j 5`. The [raw record](samples.json) includes revisions, binary checksums, tool versions, commands, logs and every observation.

Run `run.py BEFORE AFTER --before-revision BASE --after-revision CANDIDATE --layout discovered --output NEW_SAMPLES --trace NEW_TRACES` from the repository root. Unlike the authored layouts, the discovered layout builds both the shared and static targets in the retained native tree, uses Ninja's default job count in every mode and stages the discovered `libz.so` product. Struo also generates its graph, maps debug paths and stages declared products; native does not. Each mode has a separate retained build tree and home. The change tracker is disabled. The semantic edits change `zlibVersion()`, and the library is loaded and checked after every build and after reverting each arm to the original source. There is no widely depended-on edit in this run.

Median / exploratory nearest-rank p95 in milliseconds, 24 observations per cell:

| Scenario | Before | After | Native CMake/Ninja |
| --- | ---: | ---: | ---: |
| No-op | 234.67 / 257.72 | 234.53 / 251.87 | 3.73 / 4.08 |
| Warm edit | 319.74 / 410.75 | 328.45 / 352.39 | 46.60 / 54.12 |

The no-op median is effectively unchanged; the warm-edit median is 2.7% slower. Native wins both comparisons. The [separate traces](traces.tar.gz) show the before binary running `cmake -E environment` once per sample and the candidate not running it. Both traced no-ops skipped configure and both warm edits ran one configure. No traced durations are included in the table.

The regression failed on the optimized baseline because it incorrectly reused the graph when one multiline variable became two variables. The optimized candidate passed 48 CMake ShellSpec examples. The structured digest includes all inherited variables; variations in shell bookkeeping can now invalidate discovery too. The timings hold the inherited environment fixed; they do not establish behavior under that churn. The change is shipped for correct graph invalidation, not as a measured speedup.
