# Paired warm-edit experiment

This snapshot-restored experiment predates the shared digest, capture and
watcher optimizations. See the later [live-checkout profile](live-profile-journal/README.md)
and [journal control](journal-control/README.md) for the final binary. Their
different state-restoration methods must not be pooled into these results.

Unpublished. Descriptive statistics only; no parity claim or confidence interval. Ratios below 1 favor Struo. Ranges are not uncertainty bounds.

Exploratory nearest-rank build p95, at least 20 observations per cell.

First edits restore the independent seeded snapshot. Sequence edits accumulate per tool and file across rounds; round one is the first edit. No-op retains outputs and seeded compiler state. Output-only-local scenarios, if present, are not compiler-warm or shared-cache restores.

Missing behavior/output-only hooks are unsupported fixtures, not successful correctness checks:

```
behavioral_fixture=false
output_only_local_fixture=false
shared_restore=false
```

| Scenario | Tool | n | Median s | Build p95 s | Paired ratio median | Paired ratio min to max |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| no-op | native | 20 | 0.076 | 0.086 | - | - |
| no-op | patched | 20 | 0.770 | 0.889 | 10.112 | 8.953 to 11.421 |
| first-edit-0 | native | 20 | 1.602 | 1.746 | - | - |
| first-edit-0 | patched | 20 | 3.182 | 3.878 | 2.009 | 1.692 to 2.754 |
| sequence-edit-0 | native | 20 | 1.667 | 1.843 | - | - |
| sequence-edit-0 | patched | 20 | 3.145 | 3.378 | 1.912 | 1.514 to 2.334 |
| first-edit-1 | native | 20 | 2.335 | 2.503 | - | - |
| first-edit-1 | patched | 20 | 2.101 | 2.328 | 0.891 | 0.856 to 1.210 |
| sequence-edit-1 | native | 20 | 2.419 | 2.655 | - | - |
| sequence-edit-1 | patched | 20 | 2.141 | 2.245 | 0.872 | 0.815 to 0.935 |

## Controls and unsupported conditions

- Descriptive statistics only. Twenty observations permit an exploratory build p95, not parity or equivalence.
- OS page caches are not flushed; snapshot I/O can warm them. Snapshot/fetch/assertion time is excluded.
- No network proxy profiles, shared-output restore, remote publication check, failure recovery, compatibility or disk-pressure matrix.
- Compiler warmth is seeded, not asserted from elapsed time. Inspect raw compiler/state telemetry; no compile count or stage timing is fabricated.
- Optional behavior hooks compare changed and reverted behavior only; no automatic clean-build semantic oracle.
- Source file hashing and binary hashing are streaming. Full disk snapshots need space beyond the 2GiB runtime state budget.

See summary.json for samples, per-round paired ratios and provenance; source-hashes.json and setup.patch identify the prepared sources. Raw stdout/stderr, session logs, edit patches and monotonic time.json files are retained without removing failed evidence.
