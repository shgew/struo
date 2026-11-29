# CMake discovery fingerprint and exported-tree timestamp trials

Pinned discovered zlib 1.3.1, Linux, CMake 4.5.0, Ninja 1.13.2 and GCC 13.3.0. The baseline is `a3a1ec1e4e6a349458d4992ba028c49149d57f9c`; candidates are local changes on that revision. All binaries use the same optimized release settings (`CARGO_PROFILE_RELEASE_LTO=false`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`). Each [paired run](../../README.md) alternates execution order across 24 no-op and 24 warm-edit rounds per version and checks the staged `zlibVersion()` after each build and after reverting. Each JSON contains all 150 measurements and controls. p95 is exploratory and uses nearest rank.

| Trial | Scenario | Baseline median / p95 | Candidate median / p95 | Native median / p95 |
| --- | --- | ---: | ---: | ---: |
| [Fingerprint only](fingerprint.json) | No-op | 71.05 / 78.97 ms | 70.99 / 72.74 ms | 2.42 / 2.99 ms |
| | Warm edit | 115.31 / 116.97 ms | 114.73 / 116.28 ms | 31.29 / 32.35 ms |
| [Combined](combined.json) | No-op | 71.99 / 75.15 ms | 69.26 / 73.57 ms | 2.43 / 2.85 ms |
| | Warm edit | 115.44 / 116.62 ms | 112.88 / 114.18 ms | 31.28 / 32.51 ms |
| [Timestamp only](timestamp.json) | No-op | 71.81 / 73.39 ms | 71.98 / 73.63 ms | 2.46 / 2.86 ms |
| | Warm edit | 116.89 / 123.52 ms | 116.68 / 120.74 ms | 31.30 / 32.26 ms |

The fingerprint candidate kept every input and swapped the recursive JSON encoder for Starlark's native `repr` on a versioned tuple/list representation with sorted environment pairs. It was dropped: the isolated median differences were 0.06 ms for no-op and 0.58 ms for warm edit, while switching between binaries with different key formats would force discovery to reconfigure under the same lock. The combined result does not establish which change accounts for the observed difference.

The retained timestamp change fixes a reproduced failure in a shared CTest tree. A native always-run target copies undeclared data. If that data changes size-neutrally within one second, identical Ninja dry-run output and whole-second walk timestamps can leave stale data for CTest. With CMake 3.23 or later the walk records fractional mtime where the filesystem exposes it. The source walk, declared-content checks, compiler hashes, Ninja probe and build/copy lock remain. Older CMake still has whole-second precision. The walk remains a metadata heuristic, not a content check for otherwise undeclared files or a guarantee under concurrent source mutation. In isolation this was a freshness fix, not a measured speedup: no-op median increased 0.17 ms and warm-edit median decreased 0.21 ms. Native parity was not reached.
