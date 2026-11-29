# Release phase breakdown

Pinned discovered zlib 1.3.1 with examples and the change tracker disabled, as in the paired native baseline. The instrumented release was built from `425a31e2dc2c3eedcc62ec98c5fc3b6977fe40d6` with LTO disabled and 16 codegen units. The [temporary timer patch](phase-instrumentation.patch.gz), [26 observations](phase-breakdown.json) and [session logs and separate traces](phase-traces.tar.gz) are retained here. Each invocation checked the actual staged `zlibVersion()`. There were 12 no-ops, 12 edits, a seed and a revert. None replayed a persisted graph while the tracker was off.

| Interval | No-op median | Warm-edit median |
| --- | ---: | ---: |
| Process wall time | 67.47 ms | 116.17 ms |
| Workspace seeds | 8.64 ms | 8.56 ms |
| Metadata engine and adjacent configuration setters | 5.74 ms | 5.73 ms |
| Resolution cache lookup, always a miss | 0.07 ms | 0.07 ms |
| Graph derivation | 18.28 ms | 18.35 ms |
| Resolver parse plus evaluation, nested in derivation | 4.14 ms | 4.15 ms |
| Session setup | 0.40 ms | 0.40 ms |
| Target analysis through session finish | 29.87 ms | 78.40 ms |
| Exported-tree action, nested in analysis through finish | 14 ms | 59 ms |
| Product-copy action, nested in analysis through finish | 4 ms | 4 ms |

The largest measured block is fresh graph derivation. It contains the resolver parse/evaluation and the separately measured 3.66 ms of discovery subprocess work. The remaining time in that block was not separated into fingerprinting, graph expansion, and validation; subtracting subprocess medians measured in other runs would not establish a timing for any one of them. Workspace seed loading, metadata construction and resolver parse/evaluation account for about 18.5 ms of measured shared work altogether. Target analysis through session finish excluding the two recorded action execution intervals covers about 12 ms on the no-op; this includes analysis, action setup and teardown, and driver/reporting overhead, not just CMake.

The separate CMake statement traces confirm that the idle tree action still hashes declared files, walks source metadata, runs the Ninja dry run, and rehashes the compiler before accepting the result. Statement tracing increases the walk time and was not used to estimate an untraced speedup. No checks were removed and no instrumentation was left in the runtime sources.
