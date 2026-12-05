# Helix active-branch metadata discovery

Collecting missing registry metadata across already-known active branches reduces fresh-checkout seeded-cache build medians by 34.53–45.90% against the preceding unpublished Struo candidate. Leaf and core cache-restoration builds beat Cargo in all five measured pairs. These results do not establish warm-local-edit or cold-build parity.

## Question and scope

The adjacent `2026-12-04-87c02a0c-round-profile` diagnostic measures individual deferred callbacks. Metadata resolution accounted for 95 callbacks and 7.054 seconds of callback evaluation before this fix, versus six callbacks and 1.982 seconds afterward. Total expansions fall from 110 to 21; the 14 lowering callbacks and one completion callback remain. Those instrumented single observations are separate from this uninstrumented benchmark.

The previous solver returned at the first missing metadata request. The earlier batching change collected siblings already pending, but did not traverse other known branches to expose their missing dependencies. The fix continues through those active branches, collects registry requests, and returns a batch for one source before declaring success or backtracking past an incomplete branch. It preserves lock selection, feature activation, Git/directory behavior and explicit work/observation limits. It does not enumerate the whole lockfile or all historical candidates' dependencies.

## Pinned inputs and reproduction

Both executables are unpublished local release builds on base `87c02a0c5ad04f8149206ea615d43a37ea9a4826`, plus the retained patches. Fetched origin/main at measurement is `4253b4c495a222378c1782216b631635d8a2f28a`. Cargo-prelude, graph and runtime production sources match the base; unrelated newer compatibility, Apple, Go and test changes are excluded. Neither executable is an exact-main build or a published release. Previously published settled-graph, recency and receipt fixes are ancestors of this base.

- Baseline: base plus `baseline.patch`, SHA-256 `557b24f13c1ceea01acbb9e0186effb02ecf11c031120b947775abd39f83b99c`.
- Candidate: base plus `source.patch`, SHA-256 `1f43d8e1c6aac3a257f02a47ebd3788196c7bd5778455ecb61336c26976591b6`.
- Build: `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 8`. Temporary profiling instrumentation was removed before this build and both final test suites.
- Helix: `https://github.com/helix-editor/helix`, revision `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0, grammar builds disabled, Rust/Cargo 1.100.1.
- Affinity 0–7, eight jobs/slots and a 6-GiB Struo scheduling budget. `meta.json` retains host CPU/memory, tool versions, exact commands, source hashes and original fixture metadata. `original-driver.py` retains exact edits and setup.

Every observation starts at the same working path with a fresh checkout, empty local outputs/compiler state and prefetched dependencies. Struo receives the same original immutable same-orb filesystem object-store seed. Cargo retains native incremental defaults within its fresh build; neither tool inherits a local compiler-warm build. OS cache is unflushed. No competing compilation, rendering or profiling ran during timing.

Original seed creation cost 58.908448247 seconds and is excluded. Checkout/setup, dependency prefetch, seed resets, executable checks and building Struo are outside the timer. Original dependency acquisition was not remeasured. This is a same-orb filesystem-store comparison, not a cloud-cache or network-distance benchmark, warm local editing, or cold-clean acquisition parity.

`run.py` uses five interleaved triplets per unchanged/leaf/core scenario, reversing tool order on even rounds. Semantic-change/revert controls follow as separate single observations. Reproduction needs the prepared original fixture at the recorded path and both pinned executables. Use a new output directory; the runner refuses an existing samples file. Reset source and executable provenance when rebuilding another version rather than relabeling this run.

## Results

Seconds, median [minimum–maximum], five observations per cell:

| Fresh-checkout scenario | Cargo | Baseline Struo | Candidate Struo | Median time reduction vs baseline |
| --- | --- | --- | --- | --- |
| Unchanged sources | 19.312 [19.216–25.694] | 17.476 [17.352–21.060] | 9.454 [9.035–10.410] | 45.90% |
| Novel leaf comment | 20.166 [19.195–23.374] | 22.454 [22.029–26.444] | 14.089 [13.827–15.149] | 37.25% |
| Novel core comment | 19.806 [19.235–26.102] | 26.084 [25.186–31.367] | 17.078 [17.001–20.177] | 34.53% |

| Scenario | Candidate/baseline ratio of medians | Median paired ratio | Candidate/Cargo ratio of medians | Median paired ratio |
| --- | --- | --- | --- | --- |
| Unchanged | 0.54096 | 0.51861 | 0.48953 | 0.47124 |
| Leaf | 0.62748 | 0.61968 | 0.69867 | 0.71002 |
| Core | 0.65473 | 0.67239 | 0.86227 | 0.87748 |

The candidate wins 5/5 baseline pairs and 5/5 Cargo pairs in each scenario. Ratios below one mean less elapsed time. Five observations do not support p95, equivalence, a guaranteed speedup or native no-cache parity. Machine drift is visible in the ranges; keep this paired population separate from preceding experiments.

Session-log elapsed time before the first declared command falls from a median 16.312 to 8.316 seconds for leaf, and 16.300 to 7.817 seconds for core, five observations each. `phases.json` retains all session boundaries and concurrent command unions. Host probes may precede declared commands. These elapsed intervals are not CPU shares or complete causal attribution of the speedup.

Separate single-observation controls, Cargo/baseline/candidate seconds: semantic change 20.761/18.757/10.055; original-source revert 20.631/18.798/9.670. Three successful leaf smoke builds, Cargo 20.325, baseline 26.578 and candidate 14.337 seconds, remain under `smoke/` and are excluded from statistics.

## Correctness

- All 51 timed builds succeed; all 17 version/help output triplets match. The semantic fixture changes the observable version prefix, and the revert restores the original prefix.
- All 17 baseline/candidate pairs have identical 845-action identity/digest multisets. Both preserve hits/misses: unchanged 845/0, leaf 841/4, core 837/8, semantic 842/3, revert 845/0. Candidate expansions are 21 throughout, versus baseline 110.
- Every restored directory is materialized once per observation, with 548 distinct paths for unchanged builds. Both unchanged variants spawn zero declared commands.
- End-of-run source and binary hashes match their pins. A separate full rehash checks all 3,130 original seed files unchanged by size and SHA-256, in addition to the runner's seed comparison.
- Fresh uninstrumented release-mode checks pass 160 Cargo prelude tests and 63 CLI Cargo graph-resolution tests. Formatting and `git diff --check` pass. Logs live in `verification/`; test/doc changes live in `tests-docs.patch`.
- The new known-branch regression fails on the previous solver and passes with this fix. It checks discovery through known branches, lock retention, optional/unselected-candidate exclusion, input immutability and completion after observing the batch. The adjacent diagnostic retains the valid before-fix failure, an earlier invalid fixture draft, and initial instrumentation-only compilation failures.

No timed failure is omitted. Full-workspace tests, Clippy, ShellSpec, macOS, whole-editor behavior and complete compiler-command equivalence were not checked. Dependency/compiler-option/removed-source controls were not added. No Tuist project configuration is present. Test counts from earlier experiments are not coverage of this candidate.

## Evidence

Run `mise exec -- python3 check.py`, `mise exec -- python3 check-actions.py` and `mise exec -- python3 phases.py` from any extracted copy to regenerate `check.json`, `action-identities.json` and `phases.json` without the original fixture or executables. They verify retained outputs, action counts/identity, expansions, directory writes, summaries and paired ratios. The adjacent diagnostic's `analyze.py` checks its 131 per-round profiles and executable outputs separately.

`meta.json`, `samples.jsonl`, `artifact-checks.json`, `summary.json`, `validation.json`, `seed-recheck.json`, raw outputs/logs, source patches, harnesses, smoke observations and verification logs preserve provenance. Production code, tests, docs and evidence remain local, uncommitted and unpushed. No animation was regenerated.
