# Completed-output readiness with executable consumers

The candidate overlaps executable compilation with library capture, but warm
leaf edits still trail Cargo. This is an unpublished local-state diagnostic,
not a released-performance or cross-toolchain parity claim.

Measured on 2026-11-28 with pinned Helix
`1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, Cargo/rustc 1.99.0, and a
16-CPU, 8 GiB Linux orb. Every measured cell has 20 builds.

| Leaf comment edits | Cargo median / exploratory p95 | Struo median / exploratory p95 |
| --- | --- | --- |
| Baseline before | 1.518 / 1.626 s | 1.984 / 2.307 s |
| Candidate | 1.554 / 1.828 s | 1.926 / 2.208 s |
| Baseline after | 1.532 / 1.657 s | 2.036 / 2.183 s |

Median paired Struo/Cargo ratios are 1.299, 1.233 and 1.319 respectively.
The candidate's ratio of medians is 1.239, so leaf parity remains unmet.
Twenty observations provide descriptive nearest-rank p95, not equivalence.
Every outlier remains, including the 3.418 s first baseline leaf build.

Candidate core comment edits measured 1.081 / 1.203 s for Struo against
2.432 / 2.759 s for Cargo. Candidate consecutive no-ops measured
0.021 / 0.024 s against 0.071 / 0.072 s. The first no-op after a leaf edit
measured 0.024 / 0.027 s against 0.078 / 0.087 s. The consecutive no-op
block includes a 0.158 s maximum, retained despite being beyond its p95.

## Real overlap, rather than earlier notifications

All 20 candidate leaf logs show the executable compiler starting before the
library rlib capture finishes. The median overlap is 148.808 ms. The exact
per-round timestamp differences are retained in `validation.json`.

The candidate enables dependency-readiness analysis for Rust executables and
releases stable captured directory outputs and cached results after action
completion. Cache hits are marked unmaterialized until restoration. Stable
regular-file outputs can release readers before capture, after successful
execution and full input validation. Capture retains the producer's output
locks and resource reservation; digest checks and final input validation
precede result publication. No detached capture task is used.

## Controls and limits

The script runs seeded baseline → candidate → baseline blocks, avoiding the
per-edit graph-cache invalidation observed when alternating executables.
Each tool retains its own compiler/output directories in one accumulating live
checkout. Struo versions share Struo compiler state and caches, rather than
independent seeded copies. Each block seeds both tools outside its measured
cells. Cargo and Struo alternate order on identical source bytes in each edit
round. Every edit build is followed by its first no-op build.

The core-edit control runs only in the candidate block. Source changes append
comments, not semantic changes. No snapshots, network shaping or concurrent
compilation run during measurements. Native Cargo incremental stays enabled.
Sequential blocks, shared compiler history and host drift limit causal claims.
These observations do not measure high-latency restores or other toolchains.

The exact script, source patches, binary checksums, machine parameters,
versions and timestamps are retained alongside all 446 successful timings.
Validation checked all 223 Struo build logs, 80 source patches and all 1,641
archived raw files by SHA-256. `summary.json` retains every cell and pair ratio.
