# Helix borrowed graph validation experiment

Removing full-graph copies before expansion validation does not demonstrate a useful wall-time improvement. The candidate is 1.13% slower unchanged, 1.24% faster for leaf edits and 0.17% faster for core edits by ratios of medians. The production refactor was removed after this experiment. Its exact patch and executable remain identifiable here; these are negative results, not shipped improvements.

## Question and scope

The experiment replaced the per-expansion candidate-map clone and deep target copies with validation over borrowed existing and changed targets. It preserved complete validation, conflict checks, reachability, resource admission and scheduler reconstruction. It did not make those operations incremental.

This is a fresh-checkout restore from an immutable, seeded same-orb filesystem object store, not a cloud-cache, warm-local-edit or cold-clean experiment. Every observation starts without local outputs/compiler state. Cargo keeps its native incremental defaults. Dependencies are prefetched and OS cache is unflushed. Original seed creation, 58.908448247 seconds, is excluded, along with checkout/setup, prefetch, seed reset, output checks and building Struo. Original dependency acquisition was not remeasured.

## Pinned inputs and reproduction

Helix revision is `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0, grammar builds disabled, equivalent native/compiler flags, Rust/Cargo 1.100.1. Linux x86-64 AMD EPYC, affinity 0–7, eight jobs/slots and a 6-GiB Struo scheduling budget. Metadata records fresh host, memory and compiler information and the original fixture metadata.

Both executables use base `87c02a0c5ad04f8149206ea615d43a37ea9a4826`. Baseline adds `baseline.patch`, the previous metadata batching and directory reuse. Candidate adds `source.patch`; `expansion-only.patch` isolates this experiment. Both are unpublished local release builds. Baseline SHA-256 is `7382fad09226547cb169528e0db01fdfde8f65a5e0bac317c984fba0889b0fe3`; candidate is `d2a49b88b20f4f1d884d6b84cfad2d92dee4295c9a6f36f17b5bbef4ce3f59a6`. Both are verified before and after measurement.

Fetched main is `4253b4c495a222378c1782216b631635d8a2f28a`. Its graph/runtime/Cargo-prelude sources match the base, but unrelated compatibility, Go, Apple and test changes are not included. Neither executable is an exact-head build. Candidate build command is `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 8`. Disposable release dependencies were removed before measurement, preserving the pinned executable. No competing builds, profiling or rendering ran during timing.

Five interleaved triplets per scenario reverse tool order on even rounds. Every observation restores the same seed and fixed checkout path. `run.py` needs the original prepared fixture from the adjacent `2026-12-03-9cbebd57-cache-restore` experiment and refuses existing samples. `original-driver.py` retains exact commands, edits, preparation and cache policy. Reproduce through `mise exec -- python3` in a new result directory; do not change the fixed fixture path without accounting for action-key changes.

## Results

Seconds, median [minimum, maximum], n=5 per cell. No p95 or parity claim.

| Fresh-checkout scenario | Cargo | Directory-reuse baseline | Borrowed-graph candidate |
| --- | --- | --- | --- |
| Unchanged sources | 19.941 [19.758, 20.228] | 18.032 [17.671, 18.736] | 18.235 [17.537, 18.509] |
| Novel leaf comment | 19.816 [19.695, 20.254] | 23.218 [22.782, 24.928] | 22.931 [22.632, 23.405] |
| Novel core comment | 19.766 [19.736, 19.873] | 26.153 [25.641, 26.385] | 26.109 [25.856, 26.364] |

Median paired candidate/baseline ratios are 1.0113, 0.9939 and 1.0003. Candidate wins 2/5, 3/5 and 2/5 baseline pairs. It beats Cargo in all unchanged pairs and loses every leaf/core pair. Candidate/Cargo ratios of medians are 0.9145, 1.1572 and 1.3209. These results do not support crediting the refactor with fixing the remaining overhead. Do not pool them with earlier, slower measurement blocks.

Separate correctness controls, one observation/tool, excluded from the five-round statistics: semantic prefix change Cargo/baseline/candidate 19.822/18.922/18.625 seconds; original-source restoration 20.157/18.120/18.026 seconds.

## Correctness and retained failures

`mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-87c02a0c-borrowed-graph/check.py` reports `PASS: 51 builds, 17 output triplets, semantic change/revert, action counts and summaries`. All timed builds succeed, all version/help triplets match, the semantic prefix changes and reverts correctly, and summaries/action counts are independently recalculated. Seed, source and executable hashes are unchanged. Both variants preserve 845 actions and 110 expansions: unchanged 845/0 hits/misses, leaf 841/4, core 837/8, semantic 842/3, revert 845/0. Every restored directory is materialized once: 548 unchanged/core, 546 leaf. Three successful smoke observations are retained separately and excluded.

Fresh graph-analysis tests pass 290 tests, with seven ignored; workspace-validation tests pass 12. Deferred-graph integration tests pass 56 and fail one outdated memory-guard fixture. Both baseline and candidate reproduce that fixture's unexpected success. The corrected explicit-budget fixture already present on fetched main rejects 1 GiB safely and succeeds at 2 GiB on both binaries; eight public CLI controls are retained in `verification/memory-control.json`. The test-built candidate used the same source before the final release build. This is not an all-green integration-suite claim. The initial HashMap type-inference compilation error, fixed before testing, is also retained. Formatting/diff checks pass. No full workspace, ShellSpec, Clippy, macOS, complete compiler-command equivalence, dependency/option/removal control or full-editor-equivalence claim is made. No Tuist project configuration is present.

Smoke metadata reused a mutable Struo argument list, so its saved baseline argv later points to the candidate. Do not use smoke argv for binary provenance. The 51-observation runner copies that list before switching binaries and its checker validates every saved executable name; this error does not affect the timed population. Smoke output files and timings remain unaltered and excluded from performance claims.

## Evidence and delivery

`meta.json`, patches, harness, raw outputs/logs, samples, `summary.json`, `validation.json`, `check.json` and `verification/` retain this failed optimization attempt. The offline checker needs only this run directory. The candidate remains pinned locally, but its production refactor was reverted before the next selective-lowering experiment. Nothing from this experiment was committed, pushed, merged or animated.
