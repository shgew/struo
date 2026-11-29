# Initial completed-output readiness experiment

This unpublished candidate did not improve warm leaf edits. It announced
completed private files before CAS capture, but the Rust executable kind still
required complete dependency targets. Stable directory outputs also waited for
target completion. Do not use these numbers as a performance claim for the
subsequent fully wired candidate.

Measured on 2026-11-28 with the pinned Helix revision in `project-revision.txt`,
Cargo/rustc 1.99.0, and a 16-CPU, 8 GiB Linux orb. Each cell has 20 builds.

| Scenario | Previous Struo median / p95 | Candidate Struo median / p95 | Paired Cargo median / p95 for candidate |
| --- | --- | --- | --- |
| Leaf comment edits | 2.396 / 2.597 s | 2.510 / 2.696 s | 1.545 / 1.715 s |
| Core comment edits | 1.242 / 1.419 s | 1.241 / 1.462 s | 2.300 / 2.337 s |
| Consecutive no-op | 0.019 / 0.023 s | 0.024 / 0.029 s | 0.073 / 0.081 s |

The consecutive Cargo no-op block is shared, not paired with each candidate
no-op. The p95 is exploratory nearest-rank build latency. All samples and
outliers remain in `samples.tsv` and `summary.json`.

## Controls and limitations

Both tools retain independent compiler directories in one accumulating live
checkout. Baseline and candidate Struo executables share Struo compiler state,
graph caches and target memo storage. Their order alternates, and each edit is
built by Cargo and one Struo executable on identical source bytes. Tool order
alternates. A no-op follows every measured edit build.

Alternating Struo binaries also invalidated graph caches: the retained leaf
traces show graph derivation after a binary switch and graph reuse on the next
same-binary round. This confounds attributing a wall-time difference solely to
output readiness. The subsequent experiment uses seeded blocks rather than
switching executables on every edit. These phases are diagnostic controls,
not independent replications or statistical equivalence tests.

The source changes append comments, not semantic edits. There is no network
shaping, snapshot restore, dependency fetch or concurrent compilation during
the measured run. Native Cargo incremental compilation remains enabled.
The script, project patch, Struo patch, versions, machine parameters, exact
binary checksums and start/finish timestamps are retained.

All 383 timed commands succeeded. Validation checked every timing and 201
successful Struo build logs. The baseline seed's log capture accidentally
selected a concurrently started cache-GC session; that build's log is missing.
Its timing remains, and the mistake is recorded in `validation.json`. Later
collection selects build sessions explicitly. The raw archive retains 1,431
files, all checked byte-for-byte by SHA-256 after packing.
