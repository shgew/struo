# Cached-input ownership transfer

The candidate removes a full dependency-input map copy on cached-outcome replay, but the warm-local benchmark does not establish an end-to-end speedup. Its leaf median remains slower than Cargo: 2.991602 versus 1.738199 seconds, with 19 of 20 pairs lost. Keep this as a local, uncommitted optimization candidate, not a resolved leaf-loss or native-parity claim.

## Transfer inputs only after reuse succeeds

Previously, replay cloned the dependency-input map and then applied the recorded additions/removals. The candidate moves that map into the outcome after validating fingerprints, the target key, source/output changes, host observations, cached intermediate availability and fingerprint decoding. A rejected record leaves the original inputs intact for normal analysis/action execution. The existing delta round-trip test now also checks a missing intermediate followed by successful reuse after the blob becomes available.

Dependency-input construction, precedence, content-sensitive identity and freshness validation remain. This is not a persistent input-map implementation or a shortcut around dependency validation. No cache schema, action identity, target kind contract or resource limit changes.

## Pins and conditions

Both executables are unpublished local release builds on [87c02a0c](https://github.com/tuist/struo/commit/87c02a0c5ad04f8149206ea615d43a37ea9a4826), plus their retained patches. Fetched origin/main is [4253b4c4](https://github.com/tuist/struo/commit/4253b4c495a222378c1782216b631635d8a2f28a). These are controlled continuations of the prior unpublished candidate, not exact latest-main builds or tagged releases.

- Baseline executable SHA-256: `1f43d8e1c6aac3a257f02a47ebd3788196c7bd5778455ecb61336c26976591b6`, the prior metadata-frontier candidate.
- New executable SHA-256: `73cb16ceea4f1f56ccecef1c547bc72fdbb3668bbfde76e8b828c5b602fcf0c7`.
- `baseline.patch` and `source.patch` reconstruct their respective source on the base. `change.patch` isolates this turn's production/test change. Checkout hashes in `pins.json` and phase metadata verify the candidate checkout stayed unchanged throughout all three phases; they do not relabel that checkout as baseline source.
- Candidate build: `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 4`. Same optimized release profile as the baseline's eight-job build; job count here controls compilation of Struo, not the benchmark.
- Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`; Rust/Cargo 1.100.1; hx/dev debug=0; grammars disabled; affinity 0–7; eight native jobs/Struo slots and a 6-GiB Struo scheduling budget. This is not an RSS cap.
- Continue the independent native and Struo compiler/output states from the preceding warm/profile experiments. Native outputs remain outside the shared source checkout. Native incremental defaults and Struo local execution state, maximum 2 GiB, stay enabled. Dependencies are prefetched; OS cache is unflushed; cache provider is local only.

Run sequential baseline-before, candidate and baseline-after blocks. Each block has an excluded re-prime, 20 alternating native/Struo pairs each for unchanged, cumulative novel leaf and cumulative novel core edits, single source-revert pairs, and five unique semantic changes/reverts. Phase-specific edits prevent identical previous source states from prewarming edit actions. These are sequential brackets with native controls, not randomized candidate/baseline pairs or independent cold starts. No compilation of Struo, rendering or profiling runs alongside measurements.

## End-to-end results

All medians below are seconds. Main populations have 20 observations per tool in each phase.

| Warm population | Before Cargo | Before Struo | Candidate Cargo | Candidate Struo | After Cargo | After Struo |
| --- | --- | --- | --- | --- | --- | --- |
| Unchanged | 0.099098 | 0.011983 | 0.090867 | 0.011081 | 0.161351 | 0.019247 |
| Novel leaf edit | 2.142351 | 3.115230 | 1.738199 | 2.991602 | 2.127108 | 3.224114 |
| Novel core edit | 3.187156 | 2.073375 | 2.909150 | 1.999067 | 2.950684 | 1.984076 |

The candidate leaf median is 3.97% below the first baseline and 7.21% below the last, but the corresponding native controls are 18.86% and 18.28% faster. Candidate/native ratios are therefore 18.36% and 13.55% worse than the bracket ratios. That does not isolate a regression caused by the ownership change, but prevents claiming a reliable speedup from the raw Struo reduction. Core is 3.58% below the first baseline and 0.76% above the last. Unchanged builds bypass the changed path and also vary substantially. No population is pooled with historical runs or profiled observations.

Candidate ratios of medians, Struo/Cargo, are unchanged 0.12195, leaf 1.72109 and core 0.68717. Median paired ratios are 0.12119, 1.64730 and 0.68586. Candidate wins all 20 unchanged/core pairs and one leaf pair. Baseline brackets win all unchanged/core pairs and lose all leaf pairs. Candidate leaf ranges are Cargo 1.542417–3.248222 and Struo 2.438320–4.371117 seconds; the high native outlier remains. Summary files retain ranges, paired ratios and exploratory nearest-rank p95 for all 20-observation populations; these are not production tail estimates or proof of equivalence.

| Candidate controls, seconds | n/tool | Cargo | Struo |
| --- | --- | --- | --- |
| Re-prime, excluded | 1 | 3.358411 | 9.013291 |
| Leaf source revert | 1 | 3.800210 | 4.349557 |
| Core source revert | 1 | 3.299618 | 2.559731 |
| Semantic change | 5 | 2.763189 | 2.415845 |
| Semantic revert | 5 | 2.521135 | 1.560507 |

Before/after excluded primes are Cargo 3.697489/3.399261 and Struo 1.141782/6.578214 seconds. Candidate prime has 21 expansions and 845 hits; the first baseline reuses the settled graph with zero expansions, and the last baseline also has zero expansion callbacks. All primes spawn zero declared commands. Original acquisition, seed creation, checkout/setup and building Struo are not repeated inside the measurements. Moving eight inactive historical executables to the orb worktree preserved their logical paths with symlinks and verified hashes, outside the timers between the first two blocks, to provide disk headroom. Active measured binaries and warm build states were not relocated.

## Remaining elapsed overhead

Across each phase's 20 leaf session logs, median time outside declared commands is before 1.127754, candidate 0.996892 and after 1.141564 seconds. Before-first-command medians are 0.856456, 0.746734 and 0.858714; command-interval union medians are 1.973937, 1.925567 and 2.050569. These are independently summarized elapsed boundaries, not additive component medians or CPU attribution. The lower candidate bookkeeping intervals occur alongside machine/native drift, so they do not isolate this patch's effect. No new CPU profile or memory result was collected.

All 60 no-ops reuse the receipt without commands. All 120 main leaf/core edits reuse the settled graph with zero expansions, with four commands for leaf and two for core. Dependency validation/assembly and graph loading still run; the remaining leaf loss is unresolved.

## Verification and evidence

Fresh release-mode graph-analysis tests report 290 passed, zero failed and seven ignored. Formatting and `git diff --check` pass. The extended delta test verifies that a missing cached intermediate preserves dependency input contents, then checks reconstructed providers, inputs and materialization flags on success. Historical frontend test counts are not new coverage of this change. No full workspace, ShellSpec, Clippy, macOS or full-editor result is claimed. There is no root Tuist project configuration.

All 438 measured builds succeed, all 219 version/help pairs match, and 15 novel semantic changes plus 15 reverts produce their expected prefixes. All 219 session logs are retained. Sources are restored after each phase; pinned executable and checkout hashes remain unchanged. No timed failure or outlier was removed. Dependency/compiler-option/removed-source controls and complete compiler-command equivalence remain unmeasured; identity and compatibility rules were not changed.

`run.py`, the unchanged `original-driver.py`, `pins.json`, patches, phase metadata, all raw timings/outputs/logs, and `verification/` retain provenance. `check.py before`, `check.py candidate`, `check.py after` independently verify each 146-build population and its summaries; `compare.py` recomputes bracket ratios and elapsed boundaries. All four work after extraction without the fixture or executables. Runner destinations refuse overwrite; reproduction needs the retained independent warm states, exact pinned executables and new destinations/comment prefixes, not merely a clean checkout.

No new commit, push or animation. The ownership candidate and evidence remain local on main; the benchmark does not justify presenting it as a leaf-performance fix.
