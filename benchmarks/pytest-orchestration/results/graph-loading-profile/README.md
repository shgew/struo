# Wide pytest graph-loading profile

Seven page-cache-warm edits after one seed, on Linux with the existing
2,500-file fixture, Python 3.12.3, pytest 8.3.5, CPU affinity 0–7 and the
512 MiB Struo limit. Source pin: `071eb3fa5fe39d292888e8db845fb5dad3cf3d10`
plus the attached instrumentation patch. Build profile: optimized release,
thin LTO, one codegen unit, debug info stripped. Each sample verified the
exact passed IDs, one fresh pytest execution and a newly bound manifest.
This diagnostic run did not pair against native and is not a speed claim.

| Phase | Pre-run median | Post-run median |
| --- | ---: | ---: |
| Graph load | 530.2 ms | 510.9 ms |
| Full-prelude compile inside fingerprint engine | 219.7 ms | already compiled |
| Fingerprint metadata evaluation | 90.5 ms | 91.4 ms |
| Discovery input hashing, including source expansion | 45.3 ms | 45.6 ms |
| Build session construction | 108.1 ms | n/a |
| Derive manifest, including independent metadata probe | n/a | 100.8 ms |
| Write manifest | n/a | 0.3 ms |

The full source was 3,571,174 bytes. The scoped 48,985-byte compile within
graph loading took about 2.5–2.6 ms, already included in the graph row.
Full-prelude compilation accounts for roughly a fifth of the earlier
1,019 ms pre-analysis window; the exact timings came from different runs.
Post-run graph loading dominates publication, not JSON output. Phase
measurements include any tracing and sampling overhead.

An untimed `strace` of a separate seed recorded 55,000 metadata lookups
for each of 11 absent native project markers in the 5,000 fixture group
directories, 605,000 lookups across that marker set. Do not use the traced
wall time. The existing stops and native ownership rules run alongside
manifest and loading-membership checks. This finding points to repeated
negative marker lookups, not to eliminating the pre/post freshness boundary.
An exact-name directory listing is not a safe replacement for negative
path lookups on case-insensitive or case-folded filesystems. A candidate
must preserve absent-to-present changes, native ownership, symlink and
permission handling before it enters a paired timing run.
