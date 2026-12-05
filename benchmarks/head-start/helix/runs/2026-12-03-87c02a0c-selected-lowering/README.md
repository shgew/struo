# Helix selective consumer lowering

The candidate avoids constructing targets that a consumer immediately discards, but the benchmark does not demonstrate a useful wall-time improvement. Relative to the remeasured directory-reuse baseline, medians are 0.62% slower unchanged, 0.99% faster for leaf edits and 0.50% slower for core edits. The leaf/core latency loss remains unresolved. This is an unpublished candidate, not a shipped performance win.

## Question and scope

Previously each deferred consumer lowered target specifications for the complete package graph, then filtered the result. The candidate selects package IDs before external and workspace target construction. Complete package metadata remains available for dependency resolution, feature selection, duplicate names, host variants, source-provider mapping and configuration validation. Full graph validation, conflict checks, reachability, scheduler rebuilding, cache formats and action identities are unchanged. This is not fully incremental expansion or resolution.

An earlier borrowed-graph experiment removed copies around validation without a meaningful speedup. That Rust refactor was reverted. Its separate 51-build population, patches, failures and negative results remain in adjacent `2026-12-03-87c02a0c-borrowed-graph`. Do not pool the two populations or count its tests as validation of this candidate.

## Pinned inputs and reproduction

- Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0, grammar builds disabled, selected native/compiler settings shared by both routes, Rust/Cargo 1.100.1. Complete compiler-command equivalence is not established.
- Linux x86-64 AMD EPYC, 16 visible CPUs, affinity 0–7, eight jobs/slots, Struo 6-GiB scheduling budget. Fresh host, memory, compiler information and original environment/setup details are retained in `meta.json`.
- Both binaries use base `87c02a0c5ad04f8149206ea615d43a37ea9a4826`. Baseline adds `baseline.patch`, the previous metadata batching and directory reuse. Candidate adds `source.patch`, including those changes and selective lowering. Both are unpublished local release builds.
- Fetched main is `4253b4c495a222378c1782216b631635d8a2f28a`. Its graph/runtime/Cargo-prelude sources match the base; unrelated compatibility, Go, Apple and test changes are excluded. These are not exact-head binaries.
- Baseline SHA-256 `7382fad09226547cb169528e0db01fdfde8f65a5e0bac317c984fba0889b0fe3`; candidate `557b24f13c1ceea01acbb9e0186effb02ecf11c031120b947775abd39f83b99c`. Checksums and production source hashes are verified before and after measurement.
- Candidate build: `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 8`. Pinned outside disposable release dependencies; those dependencies were removed before timing. No competing build, rendering or profiling ran during measurement.

Every observation starts from a fresh checkout with no local outputs/compiler state and the same immutable, seeded **same-orb filesystem object store**. This is not cloud cache, warm local edits or a cold-clean acquisition comparison. Dependencies are prefetched; Cargo retains native incremental defaults; OS cache is unflushed. The historical 58.908448247-second seed creation is excluded, along with checkout/setup, dependency prefetch, seed reset, output checks and building Struo. Original dependency acquisition was not remeasured. Timed Struo execution includes source/output restoration.

Five interleaved triplets per main scenario reverse tool order on even rounds. `run.py` refuses existing samples and needs the original prepared fixture from `2026-12-03-9cbebd57-cache-restore`. `original-driver.py` preserves exact commands, edits and preparation. Run through `mise exec -- python3` in a new results directory, preserving the fixed fixture path and original seed; changing paths may change action keys.

## Results

Seconds, median [minimum, maximum], n=5 per tool/cell. No p95, equivalence or native-parity claim.

| Fresh-checkout scenario | Cargo | Directory-reuse baseline | Selective-lowering candidate |
| --- | --- | --- | --- |
| Unchanged sources | 19.974 [19.963, 20.807] | 17.888 [17.650, 18.254] | 17.999 [17.415, 18.246] |
| Novel leaf comment | 19.956 [19.788, 20.127] | 23.091 [22.618, 23.134] | 22.864 [22.457, 23.364] |
| Novel core comment | 20.027 [19.851, 20.249] | 26.095 [25.725, 26.785] | 26.226 [25.911, 27.176] |

Candidate/baseline ratios of medians are 1.0062, 0.9901 and 1.0050. Median paired ratios are 1.0005, 0.9929 and 0.9982. Candidate wins 2/5 unchanged, 3/5 leaf and 3/5 core baseline pairs. These mixed, small movements do not support a reliable speedup claim.

Candidate/Cargo ratios of medians are 0.9011, 1.1457 and 1.3095; median paired ratios are 0.8823, 1.1554 and 1.3095. Candidate beats Cargo in all five unchanged pairs and loses all five leaf/core pairs. The all-hit restore advantage was already present in the baseline and should not be credited to this change. Do not infer cumulative improvements from earlier measurement blocks with different absolute timings.

Separate correctness controls, one observation/tool, excluded from the five-round statistics: semantic prefix change Cargo/baseline/candidate 19.952/17.931/18.020 seconds; original-source restoration 20.429/17.600/17.481 seconds.

## Correctness and retained failures

The offline checker reports `PASS: 51 builds, 17 output triplets, semantic change/revert, action counts and summaries`. All 51 builds succeed; version/help outputs match in every triplet, including semantic change and revert. `check-actions.py` separately reports `PASS: all 17 paired Struo builds have identical 845-action identity/digest multisets`, comparing target IDs, action indices, identifiers, digests and multiplicities rather than counts alone.

Both variants retain 110 expansions and 845 actions. Hits/misses remain unchanged 845/0, leaf 841/4, core 837/8, semantic 842/3, revert 845/0. Declared command counts equal misses. Every restored directory is materialized once: 548 unchanged/core and 546 leaf. The driver verifies the immutable seed; a separate rehash confirms all 3,130 files remain unchanged. Source/executable hashes remain unchanged. Three successful smoke observations are retained separately and excluded from timing statistics.

Fresh release-mode Cargo prelude tests pass 159 tests, and CLI Cargo graph-resolution integration tests pass all 63. Coverage includes distinct host features, source identity, nonmember paths, replay, incoming features, disabled/optional/platform packages, configuration invalidation and schema-valid starters. An initial CLI test compilation ran out of disk before tests executed; its failure log is retained. Removing disposable Helix outputs allowed the identical command to pass. Formatting and diff checks pass. No new kept test was added for this behavior-preserving refactor.

No full-workspace, ShellSpec, Clippy, macOS, full-editor-equivalence or complete compiler-command-equivalence result is claimed. Benchmark controls do not establish every dependency/option/removal scenario. No Tuist project configuration is present. The earlier borrowed-graph integration fixture failure and its baseline reproduction belong to that separate experiment, not this candidate's passing test counts.

## Interpretation and evidence

Discarded target construction is removed, but the measurements do not identify a useful latency reduction. Repeated resolution, validation and scheduler rebuilding remain. A further optimization should first attribute time to individual expander implementations/rounds rather than assume the remaining cost is copying or serialization. No new profile of this candidate was collected.

Retained evidence includes `meta.json`, patches, exact harness, raw outputs/logs, samples, `summary.json`, `validation.json`, `check.json`, `action-identities.json`, `seed-recheck.json` and `verification/`. Recheck the extracted run with `mise exec -- python3 check.py` and `mise exec -- python3 check-actions.py`; neither requires a prepared fixture or the pinned executables. The selective-lowering candidate and evidence remain local, uncommitted and unpushed. No animation was regenerated or published.
