# Embedded built-in prelude

Optimized `865fcc19` versus the same revision plus the guarded embedding
patch in [raw.tar.gz](raw.tar.gz). The pinned zlib workload, Ninja 1.13.2,
compiler versions, and executable digests are in [meta.json](meta.json).
Each invocation starts a fresh process, with warmed per-lane build state.
Both Struo lanes used filesystem tracking and deterministic archives.

| Scenario | Baseline | Candidate | Ninja | Paired median change | Wins |
| --- | ---: | ---: | ---: | ---: | ---: |
| No-op | 3.36 / 3.59 | 2.96 / 3.34 | 0.78 / 1.06 | −0.42 | 17/20 |
| C++ comment edit | 212.90 / 214.96 | 210.47 / 211.30 | 199.28 / 200.79 | −2.12 | 19/20 |
| C semantic edit | 48.48 / 49.63 | 46.10 / 48.72 | 25.36 / 26.39 | −2.38 | 18/20 |

Times are milliseconds, median / exploratory nearest-rank p95, with 20
samples per cell. The paired change is the median of candidate minus
baseline within each round. See [all samples](samples.json) and the
[summary](summary.json). All 180 timed builds passed action-count,
artifact checksum, and linked-output assertions. Ninja remained faster in
every lane. A receipt-hit no-op does not load the prelude, so the no-op
difference is a control result, not an attributed optimization win.

The candidate trades 3,623,064 bytes (3.46 MiB) of Linux release executable
size for avoiding normal startup index evaluation and source assembly.
The runtime accepts generated data only if the built-in index digest and
every composed source byte still match the runtime-embedded inputs;
unsupported or stale generation falls back to the original evaluator.
The persisted schema cache format and lookup identity are unchanged.

The archive includes untimed subprocess traces, release and test logs,
and the exact patch. The test-first red lacked the embedded path; the
final release frontend suite passed 549 tests. Adversarial review found
stale-snapshot and fallback diagnostic risks in the first candidate, both
addressed before the measured build. See the separate
[phase split](../2026-11-29-2e89f141-reprofile/#frontend-phase-split) for
baseline attribution, not an additive estimate of savings.
