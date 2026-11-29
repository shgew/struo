# Native performance bar

Native phase follows the paired Struo matrix, not interleaved with it. Same prepared commit, working path, toolchain, dev profile and comment edits. Dependencies prefetched. Fresh builds have no native build artifacts; each edit restores the same native warm snapshot. Snapshot copies excluded from timing. Native incremental compilation remains enabled. Three runs do not establish build-time p95 or statistical equivalence.

| Scenario | Profile | Native | Patched Struo | Struo / native |
| --- | --- | --- | --- | --- |
| fresh | home | 16.670 s | 8.459 s | 0.51× |
| fresh | loopback | 16.670 s | 1.298 s | 0.08× |
| fresh | rtt-150ms | 16.670 s | 26.823 s | 1.61× |
| fresh | rtt-50ms | 16.670 s | 9.614 s | 0.58× |
| incremental-edit-helix-core | home | 2.247 s | 11.605 s | 5.16× |
| incremental-edit-helix-core | loopback | 2.247 s | 9.110 s | 4.05× |
| incremental-edit-helix-core | rtt-150ms | 2.247 s | 15.678 s | 6.98× |
| incremental-edit-helix-core | rtt-50ms | 2.247 s | 11.503 s | 5.12× |
| incremental-edit-helix-term | home | 1.505 s | 14.306 s | 9.51× |
| incremental-edit-helix-term | loopback | 1.505 s | 6.767 s | 4.50× |
| incremental-edit-helix-term | rtt-150ms | 1.505 s | 14.435 s | 9.59× |
| incremental-edit-helix-term | rtt-50ms | 1.505 s | 9.398 s | 6.24× |

Below 1× favors Struo; above 1× favors the native tool. This repeats one native median across cache profiles because those profiles shape only cache traffic. See [native.json](native.json) for individual samples.
