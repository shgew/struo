# CMake baseline after immutable prelude reuse

This Linux zlib 1.3.1 baseline compares optimized Struo at `5452b869e25d2c044d6decf466908031d3797c8e` against native CMake/Ninja. Both Struo arms use the same binary to show run-to-run variation. They are not before and after binaries for the shared prelude change. Do not attribute differences from older runs to that change alone.

Build Struo with `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli -j 5`. Run the adapter harness with that binary in both slots and `--layout direct`, `--layout consumer`, or `--layout discovered`. See the [adapter benchmark](../../README.md) for the workload and isolation. The discovered arm builds the shared and static targets with Ninja defaults; the authored arms build only the shared target with two jobs. All trials verify `zlibVersion()` outside the timer. There are 24 observations per arm per scenario, plus separate seed and revert checks.

Median / exploratory nearest-rank p95 (milliseconds):

| Layout | Scenario | Struo A | Struo B | Native |
| --- | --- | ---: | ---: | ---: |
| Direct | No-op | 43.48 / 44.74 | 42.88 / 45.02 | 2.47 / 2.77 |
| Direct | Warm edit | 84.58 / 88.37 | 84.94 / 91.62 | 25.99 / 28.21 |
| Consumer | No-op | 45.94 / 46.95 | 45.09 / 46.38 | 2.44 / 2.59 |
| Consumer | Warm edit | 85.74 / 89.42 | 86.13 / 91.92 | 25.68 / 26.66 |
| Discovered | No-op | 177.45 / 184.15 | 179.25 / 187.40 | 2.64 / 2.85 |
| Discovered | Warm edit | 228.63 / 235.13 | 228.14 / 237.02 | 33.58 / 36.10 |

Native remains faster in every cell. The largest absolute gap is the discovered warm edit, about 195 ms, with a similarly large gap on discovered no-ops. The no-op process trace has no configure subprocess, but still reaches Ninja graph queries and CTest discovery before launching the main build action. Next, break down the discovery time before deciding which checks or commands can be deduplicated. The traces are separate instrumented runs, not timings for the table.

Raw samples and logs: [direct](direct.json), [consumer](consumer.json), [discovered](discovered.json). Process and filesystem traces: [direct](direct-traces.tar.gz), [consumer](consumer-traces.tar.gz), [discovered](discovered-traces.tar.gz). Counts, output values, binary identity, medians and p95s were independently checked against all 450 recorded builds and controls.

Seeds and reverts are correctness controls, not comparable timing samples: native configures before its seed timer and reverts from the final timed edit, while traced Struo arms revert from the separate trace edit. The library check exercises the shared object, not the static archive.
