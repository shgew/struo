# Helix: cache optimization comparison

Unpublished local builds, measured 2026-11-28T09:45:18.067Z. Median of 3 runs per cell.

Same working and executable paths; byte-identical baseline remote seed restored before every build. Edits restore the same warm local and target cache snapshots. Snapshot copies and server/proxy startup excluded from time. Change tracker disabled for both to avoid stale watcher subscriptions after snapshot restore. Read-write caching; tools alternate within pairs. Application-level shaping, one RTT per request and new connection; bytes exclude headers. p95 is request latency, not build latency.

Build settings: Rust 1.99.0; default struo-cli features; release; CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16; cargo build --release -p struo-cli -j 4; forced struo-cas rebuild between baseline and patched; no origin/main updates.

| Scenario | Profile | Baseline | Patched | Change | Requests, before → after |
| --- | --- | --- | --- | --- | --- |
| fresh | home | 9.349 s | 8.459 s | 9.5% faster | 1226 → 1069 |
| fresh | loopback | 1.293 s | 1.298 s | 0.4% slower | 1222 → 1069 |
| fresh | rtt-150ms | 29.690 s | 26.823 s | 9.7% faster | 1226 → 1069 |
| fresh | rtt-50ms | 10.676 s | 9.614 s | 9.9% faster | 1226 → 1069 |
| incremental-edit-helix-core | home | 11.387 s | 11.605 s | 1.9% slower | 171 → 124 |
| incremental-edit-helix-core | loopback | 9.244 s | 9.110 s | 1.4% faster | 171 → 124 |
| incremental-edit-helix-core | rtt-150ms | 15.702 s | 15.678 s | 0.2% faster | 171 → 124 |
| incremental-edit-helix-core | rtt-50ms | 11.490 s | 11.503 s | 0.1% slower | 171 → 124 |
| incremental-edit-helix-term | home | 14.472 s | 14.306 s | 1.1% faster | 73 → 51 |
| incremental-edit-helix-term | loopback | 6.409 s | 6.767 s | 5.6% slower | 73 → 51 |
| incremental-edit-helix-term | rtt-150ms | 14.908 s | 14.435 s | 3.2% faster | 73 → 51 |
| incremental-edit-helix-term | rtt-50ms | 9.305 s | 9.398 s | 1.0% slower | 73 → 51 |

Full provenance, per-run timings, request p95, transferred bytes and compiled target counts: [summary.json](summary.json). Raw logs: [raw.tar.gz](raw.tar.gz).

The subsequent native baseline phase writes [the native performance comparison](NATIVE.md), including scenarios where Struo loses.
