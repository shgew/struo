# Remaining warm leaf-edit overhead

Post-replay scheduler and dependency-input bookkeeping is the largest identified remaining application hotspot. These profiles do not establish a new speedup: the previous unprofiled warm-local result still loses all 20 leaf pairs, Cargo 1.567717 s versus Struo 2.183656 s.

## Question and scope

Profile the pinned unpublished compact-graph executable, without changing product code. Keep six instrumented leaf pairs separate from the previous 20 unprofiled candidate pairs. Native and Struo retain independent compiler/output states, native incremental defaults, local cache only, prefetched dependencies and unflushed OS cache. No competing compilation, render or profile ran during collection. This is not a cold build, cloud-cache restoration or latest-main comparison.

## Pinned inputs and reproduction

Struo base is `87c02a0c5ad04f8149206ea615d43a37ea9a4826` plus `source.patch`, not fetched main `84a103c1ff759da0286acd2c833385c28bd6c52f`. The executable SHA-256 is `ba80f76b988e673dfd10bd4084e8bbe0c360746810787299896b109ef23f7b08`. `pins.json` records the build command and 22 source hashes. Helix revision is `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`; Rust/Cargo 1.100.1, hx/dev debug=0, grammars disabled, affinity 0–7, eight jobs, 6-GiB Struo scheduling budget and 2-GiB local execution state remain unchanged.

`warm-metadata.json` and `original-driver.py` retain host, commands, edit, setup and state policies. `profile.py` collects six alternating novel cumulative leaf-edit pairs plus unprofiled prime/revert pairs. `export.sh` exports symbolic stacks. Perf uses `cpu-clock:u` at 499 Hz, DWARF 16-KiB stacks and explicit `CLOCK_MONOTONIC`. The child-environment preflight checks exact equality after restoring perf-modified variables. A 36-sample control independently verifies clock alignment. Realtime/monotonic drift stays below 1 ms; attribution excludes ±1-ms boundary windows.

Run `python3 analyze.py` here to regenerate `analysis.json` from retained logs/stacks. Do not run `profile.py` against another source/state population and relabel it this run.

## Results

Previous unprofiled candidate trace intervals, n=20:

| Interval | Median |
| --- | --- |
| Session | 2.171731 s |
| Union of command intervals | 1.443539 s |
| Outside command intervals | 731.197 ms |
| Before first command | 508.064 ms |
| Through settled-graph reuse | 224.748 ms |
| Settled reuse to first command | 288.834 ms |
| Gaps and tail after first command | 210.656 ms |

Independent medians do not sum. Command union is elapsed time with at least one child command running, not isolated compiler CPU time.

Five steady profiles, rounds 1/3/4/5/6, reuse both derived and settled graphs, perform zero expansions and execute four commands each. Their 1,790 Struo-process user-CPU samples include dependency-input assembly in 289 samples (16.15%) and scheduler initialization in 91 (5.08%). All those samples occur after settled reuse and before the first command. That phase contains 943 samples, including 126 JSON and 47 cached-target samples. These inclusive buckets overlap; percentages are not wall-time shares and cannot be added.

Settled reading appears in 152 samples (8.49%), validation in 85 (4.75%, overlapping reading), JSON across callers in 212 (11.84%), and seed-key construction in only three (0.17%). Within validation, glob expansion/collection and visibility remain visible. The result does not justify bypassing freshness or validation.

Round 2 misses both graph caches, expands 21 rounds and takes 9.006753 instrumented wrapper seconds. Its commands and artifact checks succeed. The receipt reports no changed observed environment, but the miss's cause is unverified. Preserve it separately rather than treating it as a steady warm hit or dropping it.

All diagnostic elapsed times, prime and revert costs remain in `samples.jsonl`. They include profiler overhead and do not replace the unprofiled benchmark ratios. Original dependency acquisition and initial state creation were not repeated.

## Source interpretation and limits

The scheduler calls `BuildState::dependency_inputs` before entering each target build, including cached targets. Complete-list reuse still reconstructs owned maps, visits dependency edges for reader lifetimes and ordered digests, and merges target-specific inputs. `read_dependency` clones retained paths or transfers the map on its final reader. Scheduler construction and cache teardown also allocate/drop bookkeeping. Reducing this post-replay work while preserving precedence, reader ownership, digests and resource accounting is the next supported optimization target; these samples do not predict its speedup.

The profiles also contain 289 BLAKE3-root samples, 116 before the first command and 106 in gaps/tail. Only seven recover identifiable Struo callers, so attributing all of this hashing to target keys would be unsupported. Forty of 41 SHA256-root samples include `AnalysisEngine::analysis_key`; 39 occur before the first command. Provider fingerprints already use shared `OnceLock` memoization. Zstd worker samples occur during commands, without a recovered Struo caller; this does not establish critical-path compression delay.

Unknown, inlined and incomplete stacks limit attribution: 500 of 1,790 first frames are unknown. Sampling user CPU excludes kernel time and waiting. The five-hit population is diagnostic, not a tail-latency estimate. Post-replay bookkeeping is the largest identified application hotspot, not a complete explanation of the leaf loss.

## Correctness and evidence

The offline checker verifies 16 successful builds, eight matching version/help pairs, all six native timelines containing three helix-term units, zero lost samples in all 12 profiler reports, and all 20 previous steady trace boundaries. Collection rechecks the executable and 22 source hashes and restores Helix sources. `final-validation.json` records a separate final hash check.

No new product source change, product-test coverage, semantic-edit control, full-editor check, compiler-equivalence proof, peak-memory claim, animation, commit or push belongs to this profiling task. Prior semantic controls and test counts remain historical.

Retain `meta.json`, pins, exact harnesses, patch, samples, output checks, clock checks, symbolic stacks, native timelines, state classifications, analysis and logs together. Raw perf files contain stack-memory captures and remain local outside the export. The archive excludes Python bytecode caches.
