# Helix: cache optimization comparison

Historical batching-only pilot, before the independent admission fix.
Use [the final comparison](../RESULTS.md) for the complete patch. This pilot
did not improve high-latency fresh restores.

Unpublished local builds, measured 2026-11-28T09:22:34.775Z. Median of 3 runs per cell.

Same working and executable paths; byte-identical baseline remote seed restored before every build. Edits restore the same warm local and target cache snapshots. Snapshot copies and server/proxy startup excluded from time. Change tracker disabled for both to avoid stale watcher subscriptions after snapshot restore. Read-write caching; tools alternate within pairs. Application-level shaping, one RTT per request and new connection; bytes exclude headers. p95 is request latency, not build latency.

Build settings: Both local optimized release builds: Rust 1.99.0, default CLI features, CARGO_PROFILE_RELEASE_LTO=false, CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16, cargo build --release -p struo-cli -j 4. Baseline cache library forcibly rebuilt; HTTP capability preflight verified baseline absent, patched present. All 72 measured builds finished; editing the running harness caused an EOF at the packaging step, so summary and archive were produced separately with the same summarizer. No origin/main updates merged..

| Scenario | Profile | Baseline | Patched | Change | Requests, before → after |
| --- | --- | --- | --- | --- | --- |
| fresh | home | 9.334 s | 9.319 s | 0.2% faster | 1226 → 1069 |
| fresh | loopback | 1.372 s | 1.326 s | 3.4% faster | 1222 → 1069 |
| fresh | rtt-150ms | 29.380 s | 29.900 s | 1.8% slower | 1226 → 1069 |
| fresh | rtt-50ms | 10.677 s | 10.752 s | 0.7% slower | 1226 → 1069 |
| incremental-edit-helix-core | home | 11.117 s | 11.341 s | 2.0% slower | 171 → 124 |
| incremental-edit-helix-core | loopback | 9.638 s | 9.537 s | 1.0% faster | 171 → 124 |
| incremental-edit-helix-core | rtt-150ms | 15.996 s | 15.944 s | 0.3% faster | 171 → 124 |
| incremental-edit-helix-core | rtt-50ms | 12.768 s | 11.774 s | 7.8% faster | 171 → 124 |
| incremental-edit-helix-term | home | 13.343 s | 13.408 s | 0.5% slower | 73 → 51 |
| incremental-edit-helix-term | loopback | 6.664 s | 7.138 s | 7.1% slower | 73 → 51 |
| incremental-edit-helix-term | rtt-150ms | 14.895 s | 14.237 s | 4.4% faster | 73 → 51 |
| incremental-edit-helix-term | rtt-50ms | 9.552 s | 9.119 s | 4.5% faster | 73 → 51 |

Full provenance, per-run timings, request p95, transferred bytes and compiled target counts: [summary.json](summary.json). Raw logs: [raw.tar.gz](raw.tar.gz).
