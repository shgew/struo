# Replay improves, mbx still wins

The unpublished candidate reduces fresh-consumer restore-plus-build medians
by 71% unchanged, 52% leaf and 53% core against its pinned main baseline.
It still loses all 15 paired observations against released mbx 2.0.0.

## Five alternating rounds, including restoration

Seconds, median [minimum, maximum], n=5 per cell. Each observation restores
an independent base cache seed into a fresh checkout at one fixed path.
Calculate restore-plus-build per observation before taking the median.

| Source scenario | Main baseline | Two-fix candidate | mbx 2.0.0 |
| --- | --- | --- | --- |
| Unchanged | 26.220 [26.077, 31.387] | 7.610 [7.338, 9.982] | 1.470 [1.050, 2.111] |
| Leaf-comment commit | 37.388 [36.887, 47.070] | 18.010 [15.870, 20.229] | 4.837 [4.042, 6.793] |
| Core-comment commit | 34.867 [34.484, 57.479] | 16.364 [15.931, 21.218] | 4.462 [3.929, 5.137] |

Candidate reductions are 70.976%, 51.829% and 53.067%, ratios of medians.
Median paired candidate/baseline ratios are 0.284752, 0.429616 and 0.461982.
The candidate wins all 15 pairs against baseline and loses all 15 against mbx.
Candidate/mbx ratios of medians remain 5.177, 3.723 and 3.667.
Five observations do not support a build p95 or production parity claim.

Build-only medians, in the same scenario order: baseline
26.055/37.228/34.705 s; candidate 7.440/17.843/16.203 s; mbx
0.564/3.956/3.376 s. Median restore times: baseline
0.165/0.165/0.162 s; candidate 0.166/0.167/0.163 s; mbx
0.940/0.925/0.896 s. These independent medians do not add to the primary table.
Empty-output, no-cache Cargo at the base has median 14.134 s
[14.046, 19.796], n=5. That base-only reference is not an edit comparison.

## The repeated work disappears in the traces

The candidate verifies unsettled directory contents before deciding whether
to restore them, preserving rejection of changed contents. Cargo's resolver
collects the active missing metadata frontier by source rather than stopping
after one missing package. Both changes preserve explicit work budgets.

All five unchanged observations for each Struo executable report:

| Counter | Main baseline | Candidate |
| --- | --- | --- |
| Action cache hits | 845/845 | 845/845 |
| Deferred expansions | 281 | 21 |
| Directory materialization events | 4,820 | 548 |
| Unique materialized paths | 548 | 548 |

This removes 4,272 repeated directory materializations and 260 expansions.
The combined experiment does not isolate elapsed time saved by each change.
No new evaluation/apply/materialization/remainder function timers were added.

## Cache conditions and acquisition costs

This is local fresh-consumer restoration from tmpfs to root disk, with no
network shaping or remote-cache transfer. Both tools restore their own whole
cache directories. mbx's cache includes its managed Cargo targets and compiler
state; Struo's includes CAS/action-cache data, without the checkout's prior
graph/output state. These are each tool's supported cache contents, not an
equal-byte or isolated per-action lookup comparison. Paths stay fixed and OS
caches remain unflushed. Native incremental defaults remain intact; Struo's
managed local execution state stays disabled.

Empty-cache seed-build costs, n=1 each: mbx 17.001 s, baseline 66.463 s,
candidate 23.360 s. Linux dependency preparation and tool acquisition before
seeding are excluded and not timed; each seed includes acquisition the tool
performs itself. These samples are not a controlled cold-build comparison.
Snapshot copying costs 0.450/0.178/0.116 s respectively. Snapshot logical bytes
are 1,914,505,296/285,123,415/285,123,415. Estimated zstd-3 archive bytes are
699,944,074/284,505,831/284,507,954, with compression costs
0.640/0.128/0.149 s. No cache upload or download time was measured.

Fifteen mbx summaries explicitly report zero compilations starting from fetched
incremental state. Six unchanged summaries omit that line and report 20 object
hits and zero misses. This run does not demonstrate mbx's shared-incremental
headline feature. Its Cargo artifact reuse and object hits still accelerate
this workload. Disk/cache footprints do not establish process-memory use.

## Correctness, failures and restoration

`python3 verify.py` passes for 70 successful builds, including 50 main
observations, semantic changes/reverts checked against empty-output Cargo,
exact embedded commit checks, matching help output, cache hits and replay
counters. No mbx disk-pressure eviction messages occur; observed after-build
free space is at least 6,491,095,040 bytes. The runner also enforces headroom
before each mbx build. Neither tool's cache policy was overridden.

The first attempt retains 70 successful builds but triggers mbx disk-pressure
evictions. The intermediate pilot retains 38 successful builds and stops at
the next snapshot prerequisite after a mid-build pressure warning. Its
nonzero driver status and deliberate seed withdrawal remain documented.
Neither population contributes to the final table. No observation was
replaced or outlier removed. See their separate `DISK-PRESSURE.md` files.

Baseline regressions fail before the fixes: one directory-reuse case and two
metadata-frontier cases. Fresh candidate suites pass: 1,219 prelude tests
(23 ignored), 291 graph-analysis tests (seven ignored), and 57 deferred-graph
integration tests. Strict release Clippy for both changed crates/all targets,
formatting and diff checks pass. Old warm-edit test counts are not coverage
for this source. No full-workspace, ShellSpec, whole-editor, compiler-equivalence,
dependency/compiler-option/removed-source or peak-memory claim is made.

After timing, 22,930 inactive historical entries and 50,641 global Cargo
source entries were restored to their original paths and verified by SHA-256,
mode and nanosecond timestamp. Temporary backups and disposable benchmark
outputs/caches/seeds were removed. `restoration.json` records the result.

## Exact source and delivery

Tested base: `1325ae6a71c19b4bcce8b2b53996ff16f2c4c2bd` plus the five-file
`source.patch`, SHA-256
`0ca6a4d66735edb8028decda7d7a7b04a70d64c4454eb80f346c7801a83a9239`.
Normal optimized candidate binary SHA-256:
`8fea0784238fdbd1b5422400fcb73257810150533b3c69e2905474c8811613db`.
`pins.json` identifies baseline and released mbx; `meta.json`, the fixture
bundle and executed harness pin the workload and environment.

Main advanced during the final seed build to
`cd7f415c2217c20170d41121cefe8eb1a38ec5db`, batch durable small output
capture. These measurements do not include that commit. Do not label them
as measurements of the newer main. The tested worktree now lives on persistent
disk at `/home/user/struo-fresh-source`, detached at the tested base, with
uncommitted changes. The original dirty experimental root remains untouched.
No commit, push, merge, animation or Codex/Bazel benchmark occurred.
