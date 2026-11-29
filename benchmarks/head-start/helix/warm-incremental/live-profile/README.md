# Live-checkout diagnostic profile

Struo beats Cargo on consecutive no-op builds and these core comment edits,
but leaf comment edits remain 26% slower. This is an unpublished diagnostic
profile, not the snapshot-restored experiment in the parent directory and not
a marketing parity claim.

Measured on 2026-11-28 in the same 16-CPU, 8 GiB Linux orb as the parent
experiment, using Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`,
Cargo/rustc 1.99.0 and an unreleased Struo working tree. The retained binary
checksum and source patch identify the executable. These measurements include
host-file digest persistence, fresh generated-input validation and
duplicate-output CAS reuse, but precede the watcher-journal optimization.

| Scenario | Cargo median / exploratory p95 | Struo median / exploratory p95 |
| --- | --- | --- |
| Consecutive no-op | 0.078 / 0.089 s | 0.024 / 0.024 s |
| Accumulating leaf comment edits | 1.522 / 1.567 s | 1.922 / 2.062 s |
| Accumulating core comment edits | 2.335 / 2.456 s | 1.199 / 1.414 s |

Each cell contains 20 successful builds. Medians average the two middle
observations; p95 is the nearest-rank 19th observation, an exploratory estimate
with this sample size. The first leaf observations were outliers for both
tools, 4.668 s for Cargo and 4.952 s for Struo. They remain in the data.

## Controls and limitations

Both tools run in one prepared disposable checkout, retaining independent
native and Struo output/compiler-state directories. Initial source and setup
changes are captured in `initial-project.patch`. Cargo incremental compilation
remains enabled; Struo has a 2 GiB managed-state budget. Dependencies and both
tools' compiler state were already seeded during profiling. There is no
filesystem snapshot restore, shared-cache transfer or network shaping here.
The watcher is enabled. `isolate_env` runs inside `mise exec` so caller profile
overrides do not affect Cargo alone.

No-op builds run as one consecutive block per tool, after a recorded seed.
Each source edit is applied once, then both tools build those exact bytes.
Edit trials alternate Cargo-first and Struo-first. Leaf edits precede core
edits; changes accumulate, rather than resetting to a clean tree. These are
comment edits, not semantic performance measurements. Millisecond-resolution
Bash wall/user/system timings exclude log copies and patch collection.

The script stopped after leaf round 17 completed because `ls | head` received
SIGPIPE while selecting its log under `pipefail`. That completed timing was
recovered without rerunning the build. `resume.sh` records the continuation;
source patches and timing files prevented duplicate edits or measurements.
The interruption between rounds 17 and 18 is part of this diagnostic record.

Core Struo timings are bimodal: roughly 1.0 s when run before Cargo and 1.4 s
after Cargo. In this balanced order, the latter can follow two Cargo builds
since Struo's previous observation. A separate direct watcher control found
28,122 source events across two native core builds, exceeding the old
16,384-event journal and returning an unknown change set. The larger startup
path re-derived the graph; its paired faster control reused it. The subsequent
journal change is tested and measured separately, not retroactively included
in this table.

## Retained evidence

- `samples.tsv` and `summary.json`: every timing and the computed summary.
- `raw.tar.gz`: command stdout/stderr, timings, per-edit source patches and
  every Struo session log.
- `run.sh` and `resume.sh`: exact diagnostic commands. They name the original
  disposable workspace and assume already-seeded state; adapt those locations
  before rerunning. Use the parent harness for independent seeded snapshots.
- `struo-source.patch`, base revision and binary checksum: unpublished source
  provenance. Absolute prefixes in untracked diff headers were normalized so
  the patch uses repository-relative paths.
- Project revision, tool versions, configuration, initial source patch and
  start/finish timestamps: comparison parameters.

This experiment does not establish cross-toolchain parity, high-latency
performance, semantic-edit speed, or the cost of reconstructing missing
compiler state after a shared restore. The social video has not been updated.
