# Helix batched metadata discovery

Batching already-active registry requests reduces Struo's fresh-restore median by 27–35% in this unpublished diagnostic. Deferred graph expansions fall from 281 to 110 in every observation. Fresh leaf and core edits still lose to Cargo. This does not remove repeated directory materialization.

## Question and scope

Compare the existing Cargo resolver with a local change that discovers missing same-registry siblings together, instead of replaying resolution after each individual response. It does not prefetch the lockfile or dependencies of unselected candidates. Git and directory-source behavior, selection/backtracking, acquisition concurrency and the 512-observation bound remain in place.

These are fresh checkouts restoring a seeded **same-orb filesystem object store**, not cloud cache, network-shaped restoration, warm local edits or cold-clean builds. Each tool starts without local outputs/compiler state. Dependencies are prefetched and OS cache is unflushed. Native incremental defaults are preserved. The original 58.908448247-second seed creation is excluded, along with checkout/setup, prefetch, seed reset, output validation and building Struo. Acquisition of the original dependency store was not remeasured.

## Pinned inputs and reproduction

- Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0, automatic grammar builds disabled. Both routes retain tokio_unstable and target-feature=-crt-static.
- Rust/Cargo 1.100.1, Linux x86-64 AMD EPYC orb. Affinity 0–7, eight native jobs/Struo slots, Struo scheduling budget 6 GiB, not an RSS cap. Full host and compiler details are in `meta.json`'s original metadata.
- Candidate source base `87c02a0c5ad04f8149206ea615d43a37ea9a4826` plus `source.patch`. Fetched main at measurement start was `6b6f74376318c1902113e17ab60def6592c27a30`; its intervening source changes are Swift/Xcode-only, not Cargo/runtime changes. This candidate was not rebuilt from that exact head and is not published.
- Baseline binary SHA-256 `7af6d732fb85470ee3c2b79f8c31d3895e25107a45be6fa21a3184f06ae73105`, the retained release build whose recovery is published in the source base. Candidate SHA-256 `9b02dd7b7f6d3c0e4f62feae606e05d6e90bdd44365f480abf047c003f30ac74`.
- Candidate build: `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 8`. Copied and checksum-pinned before measurement; no builds, rendering or profiling ran alongside the benchmark.
- Five triplets per main scenario, reversing tool order on even rounds. Every observation uses the original fixed checkout path and resets the same immutable seed. Source edits and native/Struo commands are retained in `original-driver.py`; its checksum is in `meta.json`. The wrapper preserves variant labels and independent argv records.

`run.py` intentionally requires the original prepared state and refuses existing results. Recreate preparation using the adjacent original `2026-12-03-9cbebd57-cache-restore` run before reproducing elsewhere; changing absolute paths may change action keys. Do not reuse a warmed edited store in place of the recorded pristine seed.

## Results

Seconds, median [minimum, maximum], five observations per tool/cell. All ratios below are ratios of medians, not medians of paired ratios. With five observations, no p95 or parity claim is made.

| Fresh-checkout scenario | Cargo | Baseline Struo | Batched Struo | Struo time reduction | Batched/Cargo |
| --- | --- | --- | --- | --- | --- |
| Unchanged sources | 20.911 [19.318, 21.242] | 28.807 [28.148, 30.045] | 18.829 [18.117, 19.549] | 34.64% | 0.900× |
| Novel leaf comment | 19.772 [19.197, 20.523] | 33.536 [32.859, 35.278] | 23.891 [23.106, 24.964] | 28.76% | 1.208× |
| Novel core comment | 19.634 [19.536, 20.349] | 36.955 [35.894, 37.546] | 27.114 [26.497, 27.718] | 26.63% | 1.381× |

The median paired candidate/baseline ratios are 0.669, 0.708 and 0.738 respectively. Candidate/Cargo paired medians are 0.935, 1.208 and 1.388. The unchanged candidate loses one of five individual Cargo pairs by 11 ms, despite its lower overall median. All per-pair ratios are in `check.json`.

Separate correctness observations, one per tool and not pooled with the main cells:

| Control | Cargo | Baseline Struo | Batched Struo |
| --- | --- | --- | --- |
| Semantic version-prefix change | 19.448 | 28.748 | 20.084 |
| Original-source restore | 19.095 | 28.199 | 18.377 |

## Correctness

`mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-87c02a0c-metadata-batch/check.py` reports:

```text
PASS: 51 builds, 17 output triplets, semantic change/revert, action counts and summaries
```

All 51 timed builds succeed. All 17 Cargo/baseline/candidate triplets have byte-equal version/help output; the semantic control executes the expected changed prefix and the original-source control executes the original prefix. The driver verifies the original seed manifest, and an independent second rehash confirms all 3,130 files unchanged.

Both Struo variants retain 845 declared actions: unchanged 845 hits/0 misses, leaf 841/4, core 837/8, semantic 842/3 and revert 845/0. Unchanged builds spawn no local commands. Deferred expansions are 281 for every baseline and 110 for every candidate. Directory materializations remain 4,820 in unchanged builds and 4,818–4,820 across all controls. The improvement does not come from skipping declared build work or reducing the measured action population.

Fresh validation logs under `verification/` show 159 Cargo frontend tests and 63 CLI graph-resolution integration tests passing. The solver subset has 55 passes. The new sibling-discovery regression fails before the fix with a missing requests field and passes after. Formatting and `git diff --check` pass. No full-workspace, full-ShellSpec or Clippy claim is made. This repository has no Tuist project configuration for a history comparison.

The first CLI integration-test compilation failed because the orb filled its disk. That failure remains in `verification/cli-after.log`; deleting disposable benchmark outputs allowed the unchanged test retry to pass. Disposable release build artifacts were then removed before measurement to ensure sufficient disk space. There are no timed benchmark failures. The separate one-observation smoke is not pooled with these results.

## Interpretation and limitations

The patch removes a measured source of repeated solver replay while preserving the action population. Current interleaved controls, rather than historical medians on a different block, support the improvement. Leaf and core remain approximately 21% and 38% slower than Cargo by ratios of medians. Repeated directory restoration remains unresolved, and this run does not establish how much of the remaining wall time it causes.

Successful version/help and semantic-prefix checks do not prove full-editor equivalence, arbitrary dependency/compiler-option/removed-source changes or complete compiler-command equivalence. No new cold-clean or warm-edit population was measured. The earlier mountain animation still displays its original measurements; it was not regenerated or published with this change.

## Evidence

`meta.json`, `source.patch`, `run.py`, the exact `original-driver.py`, `samples.jsonl`, `artifact-checks.json`, `raw/`, `console.log`, `summary.json`, `validation.json`, `check.py`, `check.json`, `seed-recheck.json` and `verification/` retain the provenance, all observations, output checks, action counts, summaries, regression source and test failures/results. The optimization and this run remain local, uncommitted and unpushed.
