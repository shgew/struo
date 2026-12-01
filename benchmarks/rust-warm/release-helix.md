# Helix warm builds with release Struo

The published managed-state source improves both cases over stateless Struo.
It wins every no-op pair against Cargo and loses every semantic leaf edit.
These are local release-profile binaries, not distributed release artifacts.
This experiment does not benchmark the rejected dependency-traversal patch.

| Case (24 rounds) | Stateless Struo median / p95 | Managed Struo median / p95 | Cargo median / p95 |
| --- | --- | --- | --- |
| No-op | 37.9 / 50.5 ms | 29.0 / 34.1 ms | 78.5 / 106.0 ms |
| Warm semantic leaf edit | 6.038 / 7.197 s | 2.195 / 2.648 s | 1.706 / 2.151 s |

The managed/Cargo median paired ratio is **0.361** for no-ops (24/24 wins)
and **1.261** for edits (0/24 wins). The median paired leaf gap is **469 ms**.
The managed/stateless median paired ratio is **0.360** for edits. That
last comparison includes all changes between the two revisions as well as
the managed-state opt-in; it does not isolate the effect of the setting.
P95 uses exploratory nearest rank. Nothing here establishes broad parity.

## Reproduce

Measured on 2026-11-29 UTC, Linux x86_64 6.1.155+, 16 logical AMD EPYC CPUs,
7,963 MiB visible RAM. Rustc and Cargo 1.99.0. Helix is pinned to
`1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`. Build both Struo binaries with
`mise exec -- cargo build --release --locked --bin struo -j 4`, without
profile overrides. The stateless source was `8a3b6a3e99df8ffb3c164cbbaa09cd4baf672169`
(same product code as `a4e3a1a34c2bae30c4cf158b851024271012be64`). The managed
product source matches `3944091b345d977f61d31f628f0a245d58c8977b` byte for byte
in the crates and Cargo manifests/lockfile, built at benchmark-only descendant
`bc863551` with a local benchmark-driver edit. Full binary SHA-256 and tool
versions are in [the samples](release-helix.json).

Use the same commands and setup as [the benchmark driver](helix.py), with
`--managed-after`. Dependency caches are prefetched; each variant uses a
separate live worktree and output/cache state. Struo uses the local cache
and default watcher. The managed variant opts in with a 2 GiB retention
budget. There is no network shaping or competing compilation. Four complete
six-round order rotations pair all variants. Seeds are excluded from the warm
statistics. The driver disables Helix grammar downloads and development debug
info, removes the two unsupported upstream `rustflags` equally across all
variants, and leaves Cargo incremental compilation enabled. This is a
normalized Linux fixture, not a test of an unmodified upstream checkout.

## Correctness and phase evidence

All 144 timed invocations and three seeds succeeded. Matching source hashes
were checked per round and case, and every build's executable recognized its
current version alias. All 48 Struo no-ops ran zero action commands. Each of
the 48 edits ran both build scripts and both rustc commands. The managed run
recorded 48 successful state completions on the timed edits across two
families. This measurement did not test core edits, state loss, or revert.

The stateless and managed medians for library rustc were 4.899 and 1.217 s;
binary rustc medians were 0.493 and 0.464 s. On the managed run, the archive
capture median was 168 ms and executable capture median was 191 ms. Capture
can overlap other work; these are phase durations, not an additive breakdown
of the paired gap. Fresh input revalidation remained in the managed run,
with the reported generated-input phase at 0 ms median across the logged
checks (millisecond resolution). The next investigation should separate
critical-path output capture from compiler/link differences before picking a
product change. The no-op already wins on this fixture.

- [Raw samples and paired summary](release-helix.json)
- [Raw Struo session logs](release-helix-sessions.tar.gz), including seeds
  and tracker startup logs. Session filenames sort in invocation order;
  filter the `session started` events for `command = "build"` before pairing.

## Critical-path and dependency-search probes

Across the 24 managed leaf sessions, the median time from session start to
library rustc was 229.4 ms. From the end of library rustc to the start of
binary rustc it was 34.6 ms: archive capture overlaps binary rustc. From the
end of binary rustc to executable capture completion it was 191.3 ms, and
from there to session completion 42.5 ms. These are medians of separate
intervals; their sum is not a paired estimate of the gap to Cargo.
Compiler start boundaries are command finish timestamps minus logged
durations, not process spawn timestamps.

Separate `execve` traces of a semantic edit on the same pinned fixture showed
that both builds used `cc` and `rust-lld` and produced roughly 100 MB
executables. Struo passed 226 dependency directories to library rustc and
Cargo passed one (both also passed a native search directory). The traced
builds were not timed for comparison. A separate Struo syscall trace found
no CAS `fsync` longer than 9.6 ms in that edit; it does not rule out sync
costs on other hosts or filesystems.

To isolate library rustc search cost, replay its recorded invocation from
the Struo checkout with the original dependencies and explicit `--extern`
paths. Compare the original 226 `-L dependency=...` entries with one
directory populated once with symlinks to the 226 `.rlib`, `.rmeta`, and
`.so` files in the original search directories. Reject duplicate file names
with different targets. Use separate output and incremental directories per
variant; seed each once, then edit the version alias identically for 12
rounds with alternating variant order. Verify successful rustc exit and a
nonempty archive on each invocation. This replay excludes projection
creation, binary linking, graph execution, and CAS capture. It does not validate an
end-to-end implementation of directory projection.

| Library rustc replay (12 pairs) | Median | Range |
| --- | ---: | ---: |
| Original fanout | 1,095.2 ms | 1,070.2–1,138.4 ms |
| Flat directory | 1,101.1 ms | 1,088.8–1,153.6 ms |

The flat directory was 10.7 ms slower at the paired median and won 4 of 12
pairs. This does not support changing the search layout on this baseline.
Paired replay samples in milliseconds, rounded to three decimals:

| Round | Original fanout | Flat directory |
| ---: | ---: | ---: |
| 1 | 1070.182 | 1153.609 |
| 2 | 1082.076 | 1095.741 |
| 3 | 1083.383 | 1103.059 |
| 4 | 1101.726 | 1088.784 |
| 5 | 1095.730 | 1095.552 |
| 6 | 1100.080 | 1106.737 |
| 7 | 1094.699 | 1122.345 |
| 8 | 1138.416 | 1099.223 |
| 9 | 1095.648 | 1093.257 |
| 10 | 1091.358 | 1099.173 |
| 11 | 1088.575 | 1118.065 |
| 12 | 1099.624 | 1142.739 |

## Mainline baseline after built-in prelude reuse

The same normalized Helix fixture was rerun for 24 complete paired rounds
on Linux x86_64 with Rust/Cargo 1.99.0. Both optimized Struo binaries used
the same 2 GiB managed local execution state setting (`--managed-before
--managed-after`). The previous managed binary matches the SHA-256 recorded
above; the fresh binary was built from `5452b869e25d2c044d6decf466908031d3797c8e`
using `mise exec -- cargo build --release --locked --bin struo -j 4`. That
revision includes immutable built-in prelude reuse (`3c4f19f5`) and other
mainline changes, so the comparison does not isolate the prelude commit.
An initial run stopped at an external free-disk guard, not a harness check.
The reported run used fresh checkouts after clearing release build
intermediates. The external guard threshold was not retained here.

| Case | Previous managed median / p95 | Mainline managed median / p95 | Cargo median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 31.0 / 37.8 ms | 30.8 / 35.9 ms | 85.0 / 104.5 ms |
| Warm semantic leaf edit | 2.394 / 3.120 s | 2.386 / 2.881 s | 1.887 / 2.458 s |

Against the previous managed binary, the mainline paired median shifted by
+0.2 ms on no-ops (9/24 wins) and −21.1 ms on edits (13/24 wins). Against
Cargo, mainline won all 24 no-op pairs but only two edit pairs; its paired
median leaf gap was +502.5 ms. P95 is exploratory nearest rank.

All 144 timed builds and three seeds passed the executable version-alias
check. Historical observations from session logs not included with this
rerun found zero action commands on each no-op and four on each timed leaf
edit. Mainline took a median 231.7 ms to start library
rustc, compared with 245.8 ms on the previous managed binary; from binary
rustc exit to executable capture completion it took 197.6 vs 192.7 ms.
The run confirms that terminal output capture remains on the critical path.

- [Raw paired samples, hashes, and tool versions](main-5452b869.json)

## Cargo integration baseline blocked at seed

The optimized release build of `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d`
succeeded. In the same paired harness and pinned fixture, the previous
mainline binary (`5452b869`) seeded successfully, but `667fb3c5` failed
before rustc in deferred `cargo_graph_metadata` with `Cargo manifest
normalization exhausted its work budget`. The graph export alone reported
44 targets and no diagnostics; the failure was observed during a build,
not graph export. There are no warm timings or search-path counts for
`667fb3c5`. No resolver limit was changed to proceed.

## Rejected CAS staging experiment

On pre-regression main `5452b869`, compare its optimized Struo binary with
an optimized build of the same revision plus [the candidate](cas-staging.patch),
and native Cargo. The candidate stops writing raw staging data when the
first MiB appears compressible. Both Struo variants use `--managed-before
--managed-after` with the original 2 GiB state limit. After two attempts
hit the external disk guard, the reported run started with 8.1 GiB free.
All 144 timed builds and three seeds passed the
version-alias check.

| Case | Baseline median / p95 | Candidate median / p95 | Cargo median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 33.6 / 41.6 ms | 31.5 / 37.3 ms | 83.9 / 102.7 ms |
| Warm semantic leaf edit | 2.419 / 2.769 s | 2.419 / 2.708 s | 2.037 / 2.325 s |

Historical observations from session logs not included with this run put
the median executable capture at 187 ms before and 160 ms after
(exploratory p95: 208 and 178 ms). End to end, the candidate was
29.6 ms slower at the paired median, winning 11/24 versus baseline and
1/24 versus Cargo. The change does not touch the no-op path; the measured
2.5 ms paired no-op improvement is not attributed to this patch.

Review also found that a compressible prefix followed by a sufficiently
large incompressible tail could force a second disk pass to reconstruct the
raw staging copy, without a cancellation check during reconstruction.
The candidate was not shipped. See [all paired samples](cas-5452b869.json).
