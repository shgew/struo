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
