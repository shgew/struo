# Helix published-main diagnosis

Published Struo spends seconds preparing an edited build before its first compiler starts. Incremental compiler state and settled-graph reuse already work. Clean builds additionally pay substantial deferred resolution and acquisition costs. No product code was changed and no animation was generated.

## Question and scope

Explain the preceding published-main Helix comparison, including its leaf/core inversion and the older unpublished candidate. Diagnostic runs are separate from the original 20-pair warm medians and three-pair clean median. Single profiles do not replace those populations.

## Pinned inputs and reproduction

- Struo source: `334dffb7966b7e74c48cf7041e802863c282f997`, published main when the comparison began; unchanged throughout diagnosis.
- Release executable SHA-256: `5d749c3611ca4f76782e8a6365a7e46cda5bb74f82f89db7c30a7503bd28bf0d`.
- Helix: `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, `hx`, Rust/Cargo 1.100.1, dev debug=0, automatic grammar builds disabled.
- Same eight-CPU affinity, Cargo eight jobs, Struo eight slots and 6-GiB scheduling budget. No competing builds or rendering. Native incremental defaults retained; Struo incremental state enabled, maximum 2 GiB, except the explicitly disabled diagnostic cell.
- Local cache only. Warm states retain their own outputs and compiler state. Diagnostic clean runs empty workspace outputs, local cache and acquisition state before each build, with acquisition inside the timer. No page-cache flush.
- The sibling `2026-12-03-334dffb7-isolated-warm` retains full host metadata, adapter/setup patch, exact commands and original corrected observations. These diagnostic scripts import its driver and require its prepared state. They retain absolute paths and intentionally refuse conflicting outputs.

`diagnose.py` records the on/off/on experiment; `stable-profile.py` records normalized normal-edit profiles and Cargo verbose controls; `clean.py` records clean observations. Reproduce into new state/result destinations. Summaries can be checked without rebuilding:

```sh
mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-334dffb7-diagnosis/phases.py
mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-334dffb7-diagnosis/check-evidence.py
```

## Warm delay precedes compilation

Original comparison medians, 20 alternating pairs per cell: leaf Cargo 1.647 / Struo 4.786 s; core 2.534 / 3.772 s; unchanged 0.0743 / 0.0090 s. All 40 edited Struo logs reuse the settled graph without environment changes or deferred rediscovery. The no-op receipt path avoids the full edited-build preparation path.

The following are individual representative observations nearest each original Struo median, so each row is additive. Compiler occupancy is the union of compiler-wrapper intervals, includes linking, and is not compiler CPU time. Initial graph loading/validation ends at the scheduler's first graph-build event. Preparation includes all subsequent work before the first compiler. Intercompiler gaps include other actions and scheduling. Profiling observations remain separate.

| Observation | Initial graph | Preparation | Compiler occupancy | Intercompiler gaps | After compilers | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original leaf round 2 | 0.386 | 2.330 | 1.787 | 0.032 | 0.187 | 4.722 |
| Original core round 5 | 0.409 | 2.337 | 0.719 | 0.134 | 0.187 | 3.786 |
| Normal profiled leaf | 0.420 | 2.393 | 1.467 | 0.031 | 0.334 | 4.645 |
| Normal profiled core | 0.428 | 2.079 | 0.698 | 0.136 | 0.328 | 3.668 |

Across the original populations, preparation bucket medians are 2.687 s leaf and 2.327 s core. Bucket medians must not be added to reproduce the total median. Preparation alone is longer than Cargo's entire median leaf build.

Sampling finds a specific hotspot: `BuildState::dependency_inputs` accounts for approximately 32.42% of sampled Struo-process CPU inclusive in the normal leaf profile and 29.51% in core. Map insertion and cloning appear within it. Current source repeatedly clones dependency input maps and accumulates them in a BTreeMap, including definition-only dependencies. The measured graph has 826 targets and 257,616 definition edges. This is evidence of expensive repeated input assembly even when most actions hit cache, not a measurement assigning all preparation time to that function.

Profiles use `cpu-clock:u` at 99 Hz with DWARF stacks. Struo-only reports filter process IDs 21222, 24430 and 25393 for leaf, core and clean. Inclusive percentages overlap, stack reconstruction has unknown frames, and these are CPU sample shares, not exclusive elapsed buckets or guaranteed optimization savings.

## The core comment edit invalidates less compiler work in Struo

The leaf edit runs `helix-term` library rustc and `hx` rustc, plus two short build-script executions. The core edit runs only `helix-core` rustc and `hx` rustc; intermediate crates hit cache. In independent normalized controls, SHA-256 hashes of all six inspected metadata outputs remain unchanged after either comment edit. Struo can reuse work whose metadata inputs are unchanged.

Cargo verbose controls show a different propagation policy: the leaf edit rebuilds `helix-term`; the core edit rebuilds `helix-core`, `helix-dap`, `helix-lsp`, `helix-vcs`, `helix-view`, `helix-tui` and `helix-term`, reporting rebuilt dependencies. These controls explain the observed compiler set, not arbitrary semantic-edit safety.

The leaf edits a 7,271-line, 247,235-byte command module; core edits a 77-line, 1,784-byte crate root. This is consistent with more incremental frontend work for the leaf, but does not isolate the compiler's exact internal cause. Measured compiler occupancy is materially larger for leaf, while preparation is similar. A core edit is not inherently more expensive when its output metadata stays identical.

## Incremental state helps, but is not missing

Five alternating pairs per cell, successive novel comments, separate excluded primes/restores. Only Struo's incremental-state setting changes; Cargo remains incremental-enabled.

| State | Leaf Struo / Cargo median | Core Struo / Cargo median |
| --- | ---: | ---: |
| Enabled before | 5.115 / 1.691 s | 4.334 / 2.876 s |
| Disabled | 10.439 / 1.864 s | 13.213 / 2.702 s |
| Enabled after | 6.279 / 2.122 s | 4.677 / 2.922 s |

Disabling state increases Struo's compiler-occupancy median from 1.640 to 6.761 s for leaf and 0.813 to 9.814 s for core, relative to enabled-before. Native timings drift too, so these are not exact causal speedup multipliers. Enabling state still leaves preparation overhead. Mode-switch Struo primes cost 3.771, 55.113 and 23.632 s and are disclosed but excluded from edit medians. The configuration is restored to enabled with a 2-GiB maximum.

## Clean builds pay for deferred resolution before compiling

The original clean comparison remains Cargo 24.964 / Struo 77.306 s, three pairs, acquisition included. The following new observations explain a separate clean execution; they do not partition that earlier median or establish a new paired comparison.

| Observation | Starter graph | Resolution/acquisition/preparation | Compiler occupancy | Intercompiler gaps | After compilers | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Diagnostic clean | 0.548 | 38.849 | 22.833 | 2.087 | 0.298 | 64.615 |
| Profiled clean | 0.575 | 41.044 | 23.330 | 2.266 | 1.281 | 68.495 |

The first compiler starts 39.397 s into the unprofiled observation. Both runs have 845 action misses, 297 compiler commands, 338 local commands, 281 deferred graph expansions and zero hits. The 0.548-s starter graph bucket is not total graph-resolution time.

The unprofiled log records 267 registry/config response actions with about 14.313 s execution-interval union, and 240 archive downloads with 1.420 s union. Response execution sums to 14.352 s, indicating little response-action concurrency; archive execution sums to 10.136 s, showing substantial overlap. Combined acquisition execution occupancy is approximately 15.733 s. Another 23.116 s of precompiler preparation has neither type of acquisition execution active. These intervals are reconstructed from completion timestamps minus integer `execute_ms`, not packet timings; execution may include non-network work and graph work can overlap it. Do not label the residual as exclusively graph CPU or the union as exclusively network delay.

The clean CPU profile independently shows deferred graph expansion/evaluation: `AnalysisEngine::expand_graph` has 26.79% inclusive Struo CPU samples, and deferred evaluation 23.35%. These overlap and must not be added. This supports substantial resolver/graph overhead alongside acquisition, rather than attributing the whole clean loss to rustc or network latency.

## The older candidate had unpublished preparation optimizations

The old verified candidate on `9998e9bf` reported 2.886-s Struo / 1.869-s Cargo medians. Its retained representative 2.878-s leaf observation spent 0.442 s in initial graph work, 0.370 s in preparation, 1.930 s in compiler occupancy and 0.136 s in remaining work. Its preparation median was 0.385 s. Current preparation is much larger, while representative compiler occupancy is not.

Recovered source contains ordered definition-input grouping, FxHashMap accumulation and a cached analysis-key hash prefix that are absent from this published pin. Those mechanisms target the input-assembly/hash work visible in the current profiles. Missing unpublished preparation optimizations are therefore a strong explanation for the difference, but no same-host controlled build of that old candidate was performed. The old graph had 246,420 definition edges; host and state histories also differ. Do not call this a measured regression caused by a published commit or claim the old changes shipped.

Recovery is partial: the archived changed-file capture is available, but its latest warm archive/renderer are unavailable. The later compact-v4 experiment is unvalidated, was not imported, and is not evidence that the older measured candidate passed its tests.

## Correctness and failed attempts

`check-evidence.py` independently verifies 102 successful diagnostic builds, 46 matching paired version/help outputs, both six-output metadata controls, and 42 original/normalized edited logs with settled reuse and no environment invalidation. All artifacts respond to version/help checks. Diagnostic comment edits do not prove semantic correctness; the sibling pinned benchmark retains its separate semantic-change/revert controls. No new dependency, compiler-option, removed-source or full-editor controls were run.

Initial `profile-leaf`, `profile-core` and `stable-profile-leaf` attempts are invalid for normal-edit diagnosis: perf changes PATH and injects PERF_BUILDID_DIR, PREFIX and DEBUGINFOD_URLS, invalidating the graph. Logs and failed scripts remain. Corrected `normal-profile-*` removes/restores all four variables before Struo starts; the full-environment check passes and the normal logs verify settled reuse. An initial clean preparation attempt failed because the imported driver's default cwd referenced the original checkout; explicit cwd fixed preparation. That failed attempt is retained separately.

## Evidence and delivery

- `phase-analysis.json`, `phases.py`: additive elapsed buckets from retained event boundaries.
- `diagnostic-check.json`, `check-evidence.py`: independent statuses/output checks and acquisition occupancy.
- `samples.jsonl`, `summary.json`, `*-samples.json`, `raw/`: all observations, outputs, logs and controls. The summary includes invalid profiler attempts; only the explicitly normalized profiles support normal-edit conclusions.
- `normal-*-struo-*.txt`, `clean-struo-*.txt`: demangled process-filtered CPU reports. Whole-process-tree reports remain alongside them with a different denominator.
- `meta.json`, mode configuration files and environment checks: identity and experimental settings.

Raw perf recordings contain sampled stack memory and remain private scratch, excluded from the exported evidence. Product source remains unchanged. The Helix sources and enabled configuration are restored. All new evidence is local and uncommitted; nothing was pushed. No optimization or animation was authorized by the diagnosis request. The highest-value next experiment is a controlled, separately validated optimization of dependency-input assembly, measured with the same binary-provenance and novel-edit protocol before any animation decision.
