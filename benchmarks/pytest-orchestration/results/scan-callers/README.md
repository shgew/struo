# Native scan caller timings on wide pytest edits

On Linux, seven warm edits after one seed on the 2,500-file pytest fixture.
Rust 1.99.0, Python 3.12.3, pytest 8.3.5, CPUs 0–7, tmpfs, and the harness's
512 MiB Struo memory limit. Build `02223d97bb1e7f3458a77a97a9f1758877892617`
with the [timing patch](phase-instrumentation.patch.gz) in optimized release
mode (thin LTO, one codegen unit, strip debug info). This combines the CMake
caller timing probe and the earlier pytest phase timers. It does not change
which scans run. Use `taskset -c 0-7 python benchmarks/pytest-orchestration/results/scan-callers/reproduce.py BINARY NEW_OUTPUT`
with the pinned harness environment.

| Native scan caller | Before pytest median | After pytest median |
| --- | ---: | ---: |
| Seed discovery | 87.18 ms | 87.74 ms |
| Workspace loading | 84.97 ms | 86.22 ms |
| Analysis engine loading | 85.93 ms | 86.90 ms |
| Graph construction | 85.81 ms | 87.11 ms |
| Resolver expansion entry | 85.74 ms | 86.75 ms |
| Build session construction | 86.47 ms | not called |

Each scan visits 10,003 entries with 23 schemas. Median per-invocation sums
are 519.59 ms before pytest, 434.45 ms after pytest, and 952.92 ms across all
11 scans. Removing the two seed scans from each sample leaves 776.63 ms
median. This is attribution, not an achievable savings estimate. Separate
callers check freshness across different work; a seed result cannot certify
later state after resolver or external command execution. No check changed.
The corresponding CMake zlib diagnostic found 4.37 ms for six scans of 291
entries each.

The next largest separately timed piece was the first full portable
fingerprint-engine construction (222.14 ms; full compile alone 221.15 ms).
The second engine construction took 0.72 ms. Metadata took about 91 ms per fingerprint,
input hashing about 46 ms, and manifest derivation 101 ms including the
independent metadata evaluation. These nested timings are not additive. The
portable metadata owner is testing scoped prelude construction separately.

Every instrumented Struo edit ran pytest once, checked the exact passed IDs
and published a freshly bound manifest. No timing here compares against
native or changes the [paired release results](../literal-markers/).
[Summary with exact caller locations](summary.json), [binary hash](binary-sha256.txt)
and [raw probe output](raw.tar.gz) are retained; the archive was compared
against the original files.
