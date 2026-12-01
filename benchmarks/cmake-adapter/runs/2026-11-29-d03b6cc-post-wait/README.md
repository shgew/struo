# Discovered CMake after the Linux host-command wait change

Optimized Linux release comparison on pinned discovered zlib 1.3.1. The current binary is clean `d03b6cc53e5a4b1c0cf15f90bd2d5839017446fa`, which includes `7cdfaf96`. The older binary is clean `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d`. Both were built with `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli`. Several changes separate the revisions, so this does not isolate the host-command wait change.

| Median / exploratory p95, 24 per cell | Older Struo | Current Struo | Native CMake/Ninja |
| --- | ---: | ---: | ---: |
| No-op | 342.30 / 352.71 ms | 77.71 / 79.93 ms | 2.75 / 3.20 ms |
| Warm edit | 390.64 / 398.20 ms | 126.16 / 128.18 ms | 34.48 / 35.58 ms |

The [paired harness](../../README.md) disables the change tracker and verifies `zlibVersion()` on every build and revert. Native is still about 28× faster on no-ops and 3.7× faster on warm edits. See [all 150 samples and controls](discovered.json) and [separate file and process traces](discovered-traces.tar.gz).

## No-op attribution

Eight additional no-ops in a retained fixture used the same release binary with ordinary session logging; median wall was 76.5 ms. A separate process trace had one extra configure after switching launchers; the remaining four traces ran the warm path without configuring. The first trace is retained rather than counted as a warm sample.

| Interval | Median |
| --- | ---: |
| Configuration to schema-cache hit | 12.88 ms |
| Schema-cache hit to target analysis | 29.03 ms |
| Target analysis to session finish | 30.01 ms |
| Exported-tree build action (within analysis to finish) | 14 ms |
| Shared product copy action (within analysis to finish) | 4 ms |
| First Ninja query (relative to Struo exec, process trace) | 36.52 ms |
| Ninja discovery query (each of three, exec to exit) | 1.20 ms |
| CTest listing (exec to exit) | 1.60 ms |

Caching only Ninja or CTest output cannot account for the remaining gap. The [Ninja dirty scan](https://github.com/ninja-build/ninja/blob/v1.13.2/src/graph.cc) follows the build graph. The [CMake Ninja generator](https://github.com/Kitware/CMake/blob/v4.5.0/Source/cmGlobalNinjaGenerator.cxx) delegates building to Ninja; [Bazel rules_foreign_cc](https://github.com/bazel-contrib/rules_foreign_cc/blob/aa554e6002e686a95ef08d93f2f205c4d299c8e/foreign_cc/cmake.bzl) delegates configure and build as a declared foreign action. Neither makes Ninja's no-op an oracle for Struo's additional configure-only filesystem inputs or for concurrently copied products. The existing tree checks and lock remain in place. [Raw diagnostic samples](phases.tar.gz) are separate from paired timings.

## Exported-tree walk experiment (not adopted)

The exact exported-tree driver command from the second warm process trace was replayed against the retained discovered zlib fixture on Linux with CMake 4.5.0. Ten unprofiled invocations had a 12.30 ms median. Ten separate CMake `--profiling-format=google-trace` invocations measured 9.64 ms inside the source walk, 3.65 ms across the two compiler-identity checks, and 1.67 ms inside the Ninja dry-run wrapper. These instrumented intervals are not additive with the unprofiled timings. [All profile samples](tree-driver-profile.csv) include the first unprofiled replay's 30.39 ms outlier.

A scratch driver requested `RELATIVE` paths directly from `file(GLOB)` and `file(GLOB_RECURSE)` instead of calling `file(RELATIVE_PATH)` for each entry. It reconstructed the absolute paths for the existing type, size, and timestamp checks. Both variants preserved the exported marker and all four tree stamps' bytes and mtimes on every replay. The first pair was a seed; the remaining 24 pairs alternated order. Median / nearest-rank exploratory p95 was 11.792 / 12.305 ms for the original and 11.833 / 12.273 ms for the candidate. The candidate was slower in 14 of 24 pairs. [All pairs](tree-relative-path-trial.csv) are retained, including losses. This is a driver-only no-op trial, not a whole-build or warm-edit benchmark.
