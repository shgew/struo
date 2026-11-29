# Discovered CMake baseline after the combined resolver landed

This Linux diagnostic compares optimized Struo `5452b869e25d2c044d6decf466908031d3797c8e` and `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` against native CMake/Ninja on zlib 1.3.1 (`51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf`). The CMake adapter is identical at the two revisions. The comparison spans other changes, so it does not isolate the effect of any one shared change.

Build both revisions with `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli -j 5`. Run the [adapter harness](../../README.md) with `--layout discovered`. Each arm builds both `zlib` and `zlibstatic` with Ninja's default job count, uses independent retained state, and loads the shared library to verify `zlibVersion()` after every build. Struo also stages its product in a separate directory; the native command leaves it in the build tree. The experiment ran on Linux x86-64 with 16 visible AMD EPYC CPUs and 8,154,716 KiB of visible memory, using CMake 4.5.0, Ninja 1.13.2 and GCC 13.3.0.

Median / exploratory nearest-rank p95 (milliseconds), 24 samples per arm per scenario:

| Scenario | Earlier Struo | Combined baseline | Native | Median paired combined/earlier ratio |
| --- | ---: | ---: | ---: | ---: |
| No-op | 172.26 / 179.10 | 379.34 / 394.22 | 2.67 / 3.06 | 2.215× |
| Warm edit | 219.14 / 225.76 | 428.24 / 439.24 | 34.35 / 35.35 | 1.951× |

The combined baseline lost all 48 pairs to the earlier binary. Native was faster than either Struo binary in every timed round. No authored-layout or Apple measurements were taken for the combined revision. The harness checks semantic source edits and reverts, not compiler-option, dependency, or removed-source changes. It checks the shared object, not the static archive. Seeds and reverts are correctness controls excluded from the table: native configures before its seed timer and reverts from the final timed edit, while Struo reverts from the separate trace edit.

The no-op traces show the same process roster with no configure subprocess. They contain 6,374 filesystem stat/directory calls on the combined baseline versus 2,976 earlier. The largest elapsed trace difference occurs before the first Ninja discovery query. That interval contains 1,936 versus 532 directory-read calls and repeated probes for non-CMake markers such as `Cargo.toml` and `Package.swift`. This identifies shared graph acquisition as a place to investigate, not a measured attribution to an individual pass. On the separate traced warm edit, Struo reconfigures its retained build tree and compiles with prefix mapping; native only compiles and links. Traces were collected separately from the reported timings.

[Raw samples](discovered.json) retain the binary hashes, command lines, all 144 timed builds, three seeds, three reverts, output logs, and edit hashes. [Process and filesystem traces](discovered-traces.tar.gz) retain the separate instrumented rounds. Counts, observed library values, medians and p95s were cross-checked from the raw records.
