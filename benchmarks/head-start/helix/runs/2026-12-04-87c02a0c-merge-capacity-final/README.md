# Path-map allocation experiment

The narrower allocation change passes targeted correctness checks, but this run does not establish an end-to-end speedup. Struo loses all 20 warm leaf-edit pairs. Host drift affects both tools across the sequential baseline/candidate/baseline blocks, and normalized core results worsen. Keep this unpublished candidate separate from main and from fresh-consumer cache comparisons.

## Question and scope

Reduce repeated temporary-map growth during dependency-input assembly without extending the definition-input cache to ordinary/role dependencies. That broader caching experiment regressed and was removed. The retained candidate reserves capacity for at least the largest incoming path map and inserts transferred owned entries individually instead of letting `extend` reserve for overlapping keys. Precedence, ordered digests/providers, final-reader lifetimes, early results and existing definition-cache resource permits remain unchanged. Assembly lives in its own scheduler-state module. This is an allocation optimization, not elimination of path merging.

## Pinned inputs and reproduction

`pins.json` records 23 source hashes, exact patches, baseline/candidate checksums and the release command. Normal release candidate SHA-256: `79d4b0bd5bd88eadcaeb2506e8f3916a0e3d0a94788952b45b1944c328671b44`; baseline: `341192bff312ed7d2a869f3c8a7ab38b07a1c36999245422a772415fcc4563ea`. Source is local base `87c02a0c5ad04f8149206ea615d43a37ea9a4826` plus retained unpublished patches, not fetched main `e5ec4eba07ca7c3f0066d701a926582f44afa5b3`. The build does not include that newer main. Build: `CARGO_TARGET_DIR=/dev/shm/struo-merge-capacity-final-target mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 2`.

Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, Rust/Cargo 1.100.1, hx/dev debug0, disabled grammars, independent native/Struo compiler states and native incremental defaults remain pinned in block metadata. Eight jobs/slots on CPUs 0–7, 6-GiB Struo scheduling budget and 2-GiB local execution state. Dependencies prefetched, OS cache unflushed. No competing builds, renders or profiles during timing. Temporary release compilation artifacts were removed first. This is local warm state, not cold-clean, cloud-cache or fresh-consumer restoration.

## Results

Each main cell has 20 observations per tool, alternating Cargo/Struo within pairs. Struo baseline/candidate blocks are sequential, not randomized Struo A/B pairs. Seconds, medians:

| Population | Cargo before | Struo before | Cargo candidate | Struo candidate | Cargo after | Struo after |
| --- | --- | --- | --- | --- | --- | --- |
| Unchanged | 0.088542 | 0.010519 | 0.087613 | 0.010557 | 0.080693 | 0.009923 |
| Novel leaf edits | 2.123944 | 2.898066 | 1.979915 | 2.662181 | 1.564232 | 2.220139 |
| Novel core edits | 3.058458 | 1.648365 | 2.743153 | 1.581610 | 2.541241 | 1.444752 |

Candidate wins all 20 unchanged/core pairs and loses all 20 leaf pairs. Leaf ratio of medians is 1.344593; median paired ratio is 1.351705. Raw leaf time improves 8.14% against before and worsens 19.91% against after. Native candidate controls are 6.78% faster than before and 26.57% slower than after. Normalized leaf ratios improve 1.46%/5.26%; normalized core ratios worsen 6.98%/1.41%. Native controls expose drift but do not cancel it. These mixed results do not justify a general speedup or native-parity claim. No-op receipts bypass the changed path.

Leaf post-replay-to-first-command medians: before 318.728 ms, candidate 294.205 ms, after 248.302 ms. Outside-command medians: 801.962/763.016/677.833 ms. Time through settled reuse: 265.653/267.571/230.233 ms. These independent medians do not sum and are not isolated function timers. Candidate leaf exploratory nearest-rank build p95 is 2.897077 s versus baseline 3.488765/2.581442 s; core candidate p95 is 1.848224 s versus 2.219064/1.528853 s. Tails do not improve uniformly. `comparison.json` and each block's `summary.json` retain all populations, paired ratios, ranges and eligible p95 values.

All 120 main edit observations reuse derived and settled graphs with zero expansions, executing four leaf or two core commands. All 60 no-ops reuse receipts with zero commands. Graph inventories and canonical contents match. Excluded prime costs, n=1/tool, Cargo/Struo: before 8.505782/4.572967 s; candidate 2.741778/7.827845 s; after 2.584181/3.869262 s. Original acquisition and compiler-state creation were not repeated. One disposable pre-comparison CAS collection reclaimed 746,130,684 bytes, recorded in `cache-gc.json`; each block re-primes afterward. Active cache/compiler placement did not change.

## Correctness

`mise exec -- python3 verify.py --live` passed: 438 successful builds, 219 matching version/help pairs, 15 semantic changes and 15 reverts, graph inventories, exact binary/source hashes and restored Helix sources. Main cell counts exclude extra controls. Fresh release graph-analysis tests: 292 passed, seven ignored; strict release CLI Clippy, formatting and diff checks pass. Existing state tests cover ordinary dependencies, repeated roles, ordering/subsets, early outputs, eviction and memory pressure. This candidate did not rerun deferred integration. Earlier rejected-source integration had 56 passed and one existing low-memory expectation failure; exact old/new direct controls both exit0 and produce `ranran`. Do not count those older integration tests as coverage of this candidate.

No full-editor, compiler-equivalence, new dependency/option/removed-source, full-workspace, ShellSpec, all-target Clippy, macOS or peak-memory result is claimed. No root Tuist configuration exists. Product changes remain uncommitted/unpushed. No new animation or publication occurred.

## Evidence and earlier attempts

Run `mise exec -- python3 verify.py` offline to regenerate/verify this comparison. `verify-evidence.py` also checks three sibling experiments: `2026-12-04-87c02a0c-merged-paths`, `2026-12-04-87c02a0c-merged-paths-reprimed` and `2026-12-04-87c02a0c-merge-capacity`. Combined result: 1,314 successful builds, 657 matching output pairs. This includes rejected/interrupted attempts, not 1,314 builds of the retained candidate. The superseded prototype's lint failure (104/100) and final source-guard failure remain; its 146 candidate builds completed but it has no after block or final validation. The rejected broader cache's complete 438-build trial remains separate.

The rejected trial also retains a path-union diagnostic with independent expected maps. Twenty alternating-order repetitions across 255 captured dependency sets improve total surrogate borrowed-map time from 0.330016 to 0.294328 s and owned-map time from 0.408821 to 0.390221 s. These motivate the allocation candidate but are not build speedups. Exact source, lockfile, captured paths and log remain with that trial.

`source.patch`, `baseline.patch`, `incremental.patch`, harnesses, binary pins, raw outputs/logs, semantic controls and verification logs preserve provenance. The evidence archive includes all four siblings and file checksums, including known failures. No failed attempt or outlier was replaced by the final run.
