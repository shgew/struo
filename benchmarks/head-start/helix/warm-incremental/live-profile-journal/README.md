# Live-checkout profile with bounded path history

Struo beats Cargo on consecutive no-op builds and these core comment edits,
but leaf comment edits remain 27% slower by the ratio of medians. This
unpublished diagnostic run includes the watcher-journal fix. It does not
establish warm-edit parity across toolchains.

Measured on 2026-11-28 in a 16-CPU, 8 GiB Linux orb, using Helix
`1a3fdfda6dfdda4567af6093a6249bb2bb422fc6` and Cargo/rustc 1.99.0. The
Struo binary checksum is
`579fd0f29b0c9df86854eb649778f633f3a50457ce5fef6bedc5c91b77039f85`.
The retained base revision and source patch identify its unpublished sources.

| Scenario | Cargo median / exploratory p95 | Struo median / exploratory p95 |
| --- | --- | --- |
| Consecutive no-op | 0.084 / 0.086 s | 0.026 / 0.027 s |
| Accumulating leaf comment edits | 1.904 / 3.053 s | 2.418 / 5.074 s |
| Accumulating core comment edits | 2.479 / 2.865 s | 1.118 / 1.228 s |

Each cell contains 20 successful builds. Median per-round Struo/Cargo ratios
are 1.253 for leaf edits and 0.445 for core edits. Ratios below 1 favor Struo.
These descriptive statistics do not provide an equivalence test. The p95 is
the nearest-rank 19th observation, with substantial uncertainty at this sample
size. The leaf maxima, 3.456 s for Cargo and 5.718 s for Struo, remain in the
data.

## Controls and limits

Both tools use the same prepared disposable checkout, retaining independent
native and Struo output/compiler-state directories. Cargo incremental
compilation remains enabled. Struo has a 2 GiB managed-state budget and uses
the local cache provider. Grammar downloads are disabled and dev-profile
debug information is zero for both tools. The initial project patch captures
these changes and diagnostic comments accumulated before this run.

The script records a seed and 20 consecutive no-op builds per tool. It then
appends one leaf comment per round and builds those exact bytes with both
tools, alternating which tool runs first. Twenty core-edit rounds follow in
the same way. Changes accumulate. Source patches, log copies and evidence
collection happen outside the Bash wall/user/system timer. The watcher stays
enabled. No snapshot copies, network shaping, dependency fetches or other
builds run alongside the measurements.

This follows the earlier `live-profile` experiment in the same checkout,
after its diagnostic edits and the journal controls. It is not an independent
fresh-state replication. Both tools had slower leaf timings than in that
earlier run. Median Struo library/binary compiler times grew from about
1.032/0.399 s to 1.376/0.513 s; rlib/binary capture times grew from about
0.151/0.019 s to 0.169/0.022 s. These sequential phases do not isolate the
cause of the timing change. Use the separate journal control to assess that
specific fix.

Comment edits do not establish semantic-edit performance. This run does not
measure missing compiler-state reconstruction, high-latency shared-cache
restores, Apple or JVM compilation, or other toolchain families. The video
has not been updated with these results.

## Evidence and reproduction

- `samples.tsv` and `summary.json` retain all timings and paired edit ratios.
- `validation.json` records 122 checked timing files, 40 source patches and
  61 Struo session logs, including the seed.
- `raw.tar.gz` retains 467 files, including stdout/stderr, per-edit patches,
  timings and session logs. Each archived file matched its source bytes.
- `struo-source.patch`, base revision and binary checksum identify Struo.
  Untracked patch headers use repository-relative paths.
- Project revision, initial source patch, tool versions, configuration and
  start/finish timestamps retain the remaining comparison parameters.
- `run.sh` records the exact diagnostic script. It assumes the original
  disposable checkout and already-seeded compiler state. Adapt the paths and
  source the project adapter inside `mise exec`; do not use the script as a
  fresh-state benchmark. The parent harness supplies independent seeded
  snapshots, which answer a different question.
