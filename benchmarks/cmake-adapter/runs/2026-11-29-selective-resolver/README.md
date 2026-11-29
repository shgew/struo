# Selective built-in resolver prelude

Paired Linux release comparison on discovered zlib 1.3.1 (`51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf`). The control is clean `63e899fb25a05607d77357f54d65a2650a25eee6`; the candidate is the same revision with [selective resolver loading](candidate.patch.gz). Neither binary includes the separate build-time export-index change. Both use `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli`. The [adapter harness](../../README.md) runs with the tracker disabled and verifies the staged shared library's `zlibVersion()` for every edit and revert.

Median / exploratory nearest-rank p95 in milliseconds, 24 observations per cell:

| Scenario | Control | Candidate | Native CMake/Ninja |
| --- | ---: | ---: | ---: |
| No-op | 327.97 / 340.23 | 129.93 / 132.06 | 2.64 / 3.08 |
| Warm edit | 370.76 / 381.28 | 174.89 / 177.69 | 32.41 / 33.63 |

The candidate saves 198.04 ms on the no-op median and 195.86 ms on the warm-edit median. It still loses to native on both workloads (about 49× and 5.4× at the median). This tests one discovered layout on Linux; it does not establish gains for workspace modules, other ecosystems, or the combined index and resolver changes.

[Raw timings, binary hashes, tool versions and semantic results](discovered.json) and [separately captured syscall traces](discovered-traces.tar.gz) are included. The [loader profile](../2026-11-29-e54b6bfe-startup-baseline/README.md#release-loader-phase-attribution-on-3765d90c) reports the phases that motivated the change.
