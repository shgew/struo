# Helix directory restoration reuse

The output-cache fix eliminates repeated directory restoration in this fixture: every patched observation materializes each directory at most once. Unchanged restores fall from 4,820 materializations to 548. Wall-time medians improve by 5–10% over the previous unpublished metadata-batched build, but leaf and core edits still lose to Cargo.

## Question and scope

Freshly written directory metadata is intentionally too recent to trust. Previously, the output cache refused content verification for these directories and restored them again, continually resetting their timestamps. The fix lets them use the existing content-verification fallback, without trusting recent timestamps or following external symlinks to read their contents. Settled metadata retains its existing fast path. No cache format, action identity or resource-admission policy changes.

This is a fresh-checkout diagnostic with a seeded **same-orb filesystem object store**, not cloud cache, warm local edits or cold-clean parity. Dependencies are prefetched; local outputs/compiler state are absent before every observation; native incremental defaults remain enabled; OS cache is unflushed. The original 58.908448247-second seed creation is excluded, together with checkout/setup, prefetch, seed reset, output checks and building Struo. Original dependency acquisition was not remeasured.

## Pinned inputs and reproduction

- Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0, grammar builds disabled, tokio_unstable and target-feature=-crt-static retained for both routes.
- Rust/Cargo 1.100.1, Linux x86-64 AMD EPYC orb. Affinity 0–7, eight jobs/slots, Struo's 6-GiB scheduling budget, not an RSS cap. Full host/compiler/environment details are carried forward in `meta.json`'s original metadata.
- Both binaries use source base `87c02a0c5ad04f8149206ea615d43a37ea9a4826`. Baseline adds `baseline.patch`, the previous metadata-batching change. Candidate adds `source.patch`, including that change and the directory-cache fix. Both are unpublished local release builds.
- Fetched main before this experiment is `0e6449f8b2c4d6c4d4d6726421fbfe8d457ba8c0`. Intervening source changes are Swift/Xcode-only, not Cargo/runtime changes. These binaries were not rebuilt from that exact head.
- Baseline SHA-256 `9b02dd7b7f6d3c0e4f62feae606e05d6e90bdd44365f480abf047c003f30ac74`; candidate `7382fad09226547cb169528e0db01fdfde8f65a5e0bac317c984fba0889b0fe3`. Both checksums are verified before and after measurement.
- Candidate build: `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 8`. Release artifacts were removed before the timed matrix, matching the previous experiment's disk-space policy. The pinned executable is retained outside the disposable build directory. No competing builds, rendering or profiling ran alongside measurement.
- Five interleaved triplets per main scenario, reversed tool order on even rounds. Every observation resets the original immutable seed and uses the same fixed checkout path. Exact commands, edits, setup and compiler-state policy are retained in `original-driver.py`, unchanged from the previous run. Metadata records its checksum and each production source hash.

`run.py` requires the original prepared fixture and refuses existing results. For a fresh reproduction, first recreate preparation from the adjacent original `2026-12-03-9cbebd57-cache-restore` experiment. Preserve its fixed working path and pristine seed; alternate paths may change action keys. Run the wrapper through `mise exec -- python3` in a new result directory.

## Results

Seconds, median [minimum, maximum], n=5 per tool/cell. Time reductions and candidate/Cargo values are ratios of medians. These are exploratory comparisons, not p95 estimates or parity claims.

| Fresh-checkout scenario | Cargo | Metadata-batched baseline | Directory-reuse candidate | Struo time reduction | Candidate/Cargo |
| --- | --- | --- | --- | --- | --- |
| Unchanged sources | 28.098 [22.034, 37.759] | 24.723 [19.732, 32.562] | 22.503 [17.643, 26.307] | 8.98% | 0.801× |
| Novel leaf comment | 26.450 [20.237, 29.576] | 31.912 [24.007, 33.355] | 28.769 [23.092, 31.558] | 9.85% | 1.088× |
| Novel core comment | 28.749 [20.465, 33.067] | 37.600 [28.513, 43.378] | 35.583 [25.767, 37.943] | 5.36% | 1.238× |

Median paired candidate/baseline ratios are 0.901, 0.947 and 0.904 respectively. Candidate beats the baseline in 5/5 unchanged pairs, 4/5 leaf pairs and 3/5 core pairs. It beats Cargo in all five unchanged pairs and loses all five leaf and core pairs. Median paired candidate/Cargo ratios are 0.801, 1.088 and 1.259. Individual ratios remain in `check.json`.

There is substantial timing drift in both controls. Do not pool this population with the earlier metadata-batching run, infer a cumulative speedup from their absolute times, or read the small median gains as guaranteed improvements in every pair. The large reduction in directory writes does not imply a similarly large wall-time reduction. This experiment does not partition the remaining graph/verification cost.

Separate correctness controls, one observation per tool and excluded from the five-round statistics:

| Control | Cargo | Baseline | Candidate |
| --- | --- | --- | --- |
| Semantic version-prefix change | 19.536 | 20.008 | 17.398 |
| Original-source restore | 19.953 | 19.488 | 17.781 |

## Correctness

`mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-87c02a0c-directory-reuse/check.py` reports:

```text
PASS: 51 builds, 17 output triplets, semantic change/revert, action counts and summaries
```

Every timed build succeeds. All 17 triplets have byte-equal version/help output, including the expected semantic prefix and restored original prefix. The checker independently recomputes summaries, paired ratios, action counts and per-path restoration counts. The original seed manifest is verified by the driver and independently rehashed afterward: all 3,130 files are unchanged. Production source hashes and both executable checksums are unchanged.

Every variant retains 845 declared actions and 110 deferred graph expansions. Hits/misses remain unchanged 845/0, leaf 841/4, core 837/8, semantic 842/3 and revert 845/0. Unchanged restores spawn no local commands. Baseline unchanged builds always materialize 4,820 directories, up to 17 times per path. Candidate unchanged builds always materialize 548 distinct directories exactly once, 88.63% fewer materializations. Across all 17 candidate observations, the 546–548 materializations equal the number of distinct restored paths, with no repeat. Baseline controls range from 4,817 to 4,820 materializations.

Fresh release-mode graph-analysis tests pass: 290 passed, zero failed, seven ignored. The new regression fails before the production fix at the fresh-directory output-match assertion, then passes after; its same-length content rewrite remains rejected. Existing external-symlink no-read, mutation, restoration ordering and recovery tests pass in the same run. Formatting and `git diff --check` pass. No full-workspace, ShellSpec, Clippy, macOS or full-editor equivalence claim is made. No Tuist project configuration is present for a history comparison.

Three successful preflight observations are retained under `verification/smoke/`, excluded from the timed matrix. Their variable timings did not establish an improvement; the subsequent interleaved matrix is the comparison. The pre-fix test failure is retained under `verification/before.log`. There are no omitted timed failures. Dependency/compiler-option/removed-source controls and complete compiler-command equivalence are not established by version/help and semantic-prefix checks.

## Evidence and delivery

`meta.json`, `baseline.patch`, `source.patch`, `run.py`, `original-driver.py`, `samples.jsonl`, `artifact-checks.json`, `raw/`, `console.log`, `summary.json`, `validation.json`, `check.py`, `check.json`, `seed-recheck.json` and `verification/` retain the complete method, observations, validation and test failure/results. Recheck with `check.py` without executing a build. The optimization, regression and this evidence remain local, uncommitted and unpushed. No animation was regenerated or published.
