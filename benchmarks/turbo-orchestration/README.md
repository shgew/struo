# Turbo output snapshot orchestration

This experiment compares the Struo adapter before and after coalescing output scans and copying each identical whole-tree root only once. The native control uses Turborepo 2.11.13 directly. The benchmark pins the fixture by Git tree, verifies Node 26.10.0, pnpm 10.19.0 and the installed Turbo version, and checks that the Struo executable digests stay constant through the run.

Run with the pinned Node and pnpm already on `PATH`, and keep both executables unchanged until timing is complete:

```sh
python3 benchmarks/turbo-orchestration/run.py /path/to/baseline/struo /path/to/candidate/struo /path/to/results
```

`fixture` is the seven-package acceptance workspace with checkout-local install and generated paths ignored. `overlap` adds 256 generated chunks and overlapping positive output globs. Each tool gets its own Git checkout, home, install, cache and retained outputs. Each scenario has 20 no-ops and 20 edits per tool, rotating the order. Each no-op reuses the last build, and each edit changes the core greeting read by the web build. The script checks the expected hit or miss, final HTML and every generated chunk outside the timer. Setup and seed builds are retained but excluded. The p95 is nearest-rank and exploratory. These are local-cache measurements, not a remote benchmark.

## Results

Linux x86-64 orb, 16 visible CPUs, Rust 1.99.0, debug Struo binaries with debug info disabled, tracker enabled. Struo baseline: `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`. The timed candidate differs only by the adapter patch itself; see `results/candidate.patch.gz`. All 240 timed builds and six seeds passed output and cache checks, and the harness verified unchanged executable checksums.

| Scenario | Before median / p95 | After median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| Fixture no-op | 191 / 198 ms | 184 / 189 ms | 33 / 45 ms |
| Fixture warm edit | 260 / 267 ms | 253 / 262 ms | 328 / 351 ms |
| Overlap no-op | 197 / 211 ms | 190 / 205 ms | 37 / 52 ms |
| Overlap warm edit | 293 / 304 ms | 266 / 285 ms | 337 / 354 ms |

Warm-edit median improved 9.3% on the overlap fixture and 2.6% on the original fixture. After lost to before in four of 80 pairs and to native in all 40 no-op pairs. It beat native on all 40 warm edits. The small no-op differences between Struo variants are not attributed to capture, which is not on the no-op path. The native no-op lead remains. These results do not establish release-build parity.

`results/raw.tar.gz` retains timings, stdout/stderr, Struo sessions, the initial tracker-off process traces, and regression logs. An earlier tracker-off benchmark trial ran concurrently with an executable rebuild and failed a no-op cache assertion; it is not used in the table. Another diagnostic used the preceding revision of scan pruning and is likewise not pooled. A broader nested-tree replay rewrite was abandoned after review found changes to symlink and directory behavior. This round retains the existing replay and negation implementation, including the pre-existing child-first overlap limitation.

## Resolver exclusion memoization (not shipped)

The candidate expanded workspace output exclusions once, on the first nonroot task, and filtered them once per distinct package directory. A paired graph-only diagnostic forced fresh resolution of the same synthetic snapshot with 144 runnable tasks in 12 packages and 576 output patterns. It warmed the prelude schema cache separately for each executable and checked that all returned target lists were identical. Across 20 alternating **debug-build** pairs, query median / exploratory p95 fell from 2.889 / 3.016 s to 1.421 / 1.494 s; the candidate was faster in all 20 pairs. This isolates an uncached resolver workload, not a no-op build or a native comparison.

The pinned native build benchmark was repeated on `a4e3a1a34c2bae30c4cf158b851024271012be64` plus the exclusion patch, using the same tracker-on, debug-build configuration and 240 checked samples. The small end-to-end fixtures show mixed results:

| Scenario | Before median / p95 | After median / p95 | Native median / p95 | After slower than before |
| --- | ---: | ---: | ---: | ---: |
| Fixture no-op | 193 / 229 ms | 189 / 213 ms | 36 / 47 ms | 7 of 20 |
| Fixture warm edit | 267 / 304 ms | 265 / 282 ms | 325 / 395 ms | 8 of 20 |
| Overlap no-op | 192 / 219 ms | 192 / 205 ms | 41 / 53 ms | 11 of 20 |
| Overlap warm edit | 273 / 282 ms | 278 / 303 ms | 334 / 361 ms | 15 of 20 |

The candidate again beat native on all 40 warm edits and lost all 40 no-ops. The overlap warm-edit median and p95 regressed against Struo before; do not interpret the resolver gain as a general build-loop speedup. In a separate tracker diagnostic, the first no-op after an edit took about 197 ms and reported the edit and generated writes in the source-change window. Later no-ops accepted the build receipt and took about 85 ms. That comparison locates the extra work after the edit but does not isolate the remaining startup cost.

`results/exclusions-pre-shared/` retains the exact adapter patch, executable checksums, summaries, graph diagnostic reproducer and samples, checked build timings and logs, and tracker diagnostic. These measurements predate the shared baseline integration.

### Optimized comparison on the published shared runtime

The same commands and observable output checks were rerun after the shared runtime landed. Both Struo binaries were built with `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_INCREMENTAL=0 mise exec -- cargo build --locked --release -j 4 -p struo-cli --bin struo`. The published control was `cb8516ba09cd2c8e24f8180c085b3c4b9f69d27f`; the candidate was that control plus the retained patch. Host: 16 visible AMD EPYC CPUs, about 7.8 GiB visible RAM, Linux x86-64. Benchmark locally with tracker enabled, two Struo CPU slots and a 1 GiB action memory budget; native uses concurrency two. The edit sequence changes the core greeting read by the requested web build; there is no separate leaf-edit or remote-cache control.

| Scenario | Shared baseline median / p95 | Candidate median / p95 | Native median / p95 | Candidate slower than baseline |
| --- | ---: | ---: | ---: | ---: |
| Fixture no-op | 35.8 / 44.6 ms | 34.9 / 40.6 ms | 34.5 / 47.6 ms | 4 of 20 |
| Fixture warm edit | 109.0 / 120.5 ms | 106.7 / 118.3 ms | 335.7 / 378.9 ms | 9 of 20 |
| Overlap no-op | 36.9 / 38.5 ms | 35.2 / 36.8 ms | 40.1 / 42.2 ms | 2 of 20 |
| Overlap warm edit | 116.0 / 123.0 ms | 117.0 / 123.2 ms | 337.0 / 358.9 ms | 12 of 20 |

Each cell has 20 observations; p95 is exploratory nearest rank. All 240 timed builds and six seeds passed cache and output checks. The candidate lost nine fixture no-op pairs against native and won the other 71 comparisons. The optimized forced-resolution diagnostic fell from 178.5 to 174.2 ms at the median, but exploratory p95 rose from 190.5 to 194.6 ms. These mixed results did not justify shipping the candidate. They also do not establish equivalence to native, even though the large debug no-op deficit was absent on these fixtures.

See `results/exclusions-release-shared/` for revisions, binary checksums, raw observations, tool output and session logs. Both release builds succeeded; the combined release integration test command failed to compile `struo-cas` on both baseline and candidate with the same Serde trait errors. The pre-shared targeted test run passed all 19 cases. Reproduce the optimized measurements with the pinned runner command above and run `python3 benchmarks/turbo-orchestration/results/exclusions-pre-shared/graph-probe.py BEFORE AFTER` for the separate forced-resolution diagnostic.

### Current-main repeat control

On `e84417df1e048c61c70fbbe1fa73551ab85c71fe`, both Struo arms used the same optimized binary, built with the command above. The unchanged binary was passed as both `BEFORE` and `AFTER` to the pinned runner, which seeded independent workspaces. This checks both the previous no-op gap and the variation between identical binaries. All 240 timed builds and six seeds passed cache and output checks.

| Scenario | Struo arm A median / p95 | Struo arm B median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| Fixture no-op | 30.6 / 32.4 ms | 30.1 / 32.1 ms | 33.1 / 34.6 ms |
| Fixture warm edit | 91.9 / 96.2 ms | 91.4 / 94.8 ms | 298.3 / 301.5 ms |
| Overlap no-op | 31.5 / 32.7 ms | 31.0 / 33.3 ms | 36.4 / 40.4 ms |
| Overlap warm edit | 104.4 / 107.3 ms | 103.5 / 106.7 ms | 308.1 / 317.5 ms |

There were 20 observations per cell. Both Struo arms were faster at the median and exploratory p95 in all four measured cases. Arm A lost no pairs against native; arm B lost one no-op pair on each fixture. These are fixture-specific measurements on one host, not a claim of statistical equivalence, a tail guarantee, or an improvement attributable to any one intervening commit. No adapter patch was made in this round. Raw samples, logs, binary checksums and source revision are in `results/release-repeat-control/`.

Adversarial review recomputed all timings and found no blocker to that narrow result. The runner uses all six orders, but 20 rounds put A first eight times and B and native first six times each. Both Struo arms had lower medians than native within each order slot. In each Struo arm and fixture, 19 of the 20 no-ops were first-after-edit builds and required receipt validation. The timings are external CLI wall time: native launches package scripts through pnpm, while Struo invokes the resolved scripts directly. The pinned graph, task counts and changed HTML corroborate the runnable workload, but native task IDs and complete output inventories were not compared. Retained-output no-ops do not prove delete-and-restore behavior or output-glob correctness.

A separate debug-logging run with the optimized binary checked one seed, one semantic edit and four no-ops. The four no-ops took 29.9–30.5 ms and still entered graph analysis; the receipt could not bypass validation because of either a source change or a snapshot manifest observation. This is a path diagnostic, not part of the comparison. The raw diagnostic is retained separately in `receipt-diagnostic.tar.gz`.

## Reference implementations

- [Turborepo task hash](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-task-hash/src/lib.rs#L620-L706) combines package files, global and dependency hashes, external dependency identity, outputs, and environment. Struo does not replace its own source validation with that hash.
- [Turborepo task output caching](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-run-cache/src/lib.rs#L796-L847) walks output inclusions and exclusions and deduplicates selected paths. [Native local cache publication](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-cache/src/fs.rs#L312-L332) writes one archive and publishes it atomically. [Native restore](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-run-cache/src/lib.rs#L622-L678) can skip restoring unchanged outputs when an output watcher is connected.
- [Bazel rules_js](https://github.com/aspect-build/rules_js/blob/f5f3e319f89b29ebd7bf542d607efe77316cc515/js/private/js_run_binary.bzl#L294-L322) assembles declared transitive JS inputs and optional staging. It [declares the binary's files and output directories](https://github.com/aspect-build/rules_js/blob/f5f3e319f89b29ebd7bf542d607efe77316cc515/js/private/js_run_binary.bzl#L423-L441) instead of rerunning a native package-graph probe to recover them. This comparison supports retaining explicit inputs and outputs, not assuming arbitrary Turbo graphs can be inferred from the lockfile alone.
