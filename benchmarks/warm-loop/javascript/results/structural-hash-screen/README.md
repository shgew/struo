# Structural hashing screen

No production candidate was accepted. The baseline is optimized `2e89f141b19d276e0ee547947971224b31c9c59f`, whose executable code is unchanged at the evidence-only `0b8ba5c7`. In the preceding phase control, portable hashing took 125.5 ms across two independent observations. That span includes walking, canonicalization, metadata and reads, not just BLAKE3.

**Fewer bytes.** The existing per-target canonical map already reads a symlink target only once at its first occurrence. A test written before the CPU experiment ran real Jest after changing only the final byte of a 262,145-byte dependency, preserving size, mode, and mtime. The portable fingerprint changed and the action missed; reverting the byte restored the exact binding and hit. Prefix sampling and size/mtime shortcuts cannot replace the live full-content digest. No trusted immutable object supplying the exact mode-prefixed source digest was available.

**Parallel work.** Adversarial review rejected parallel filesystem lookahead under the existing observation contract. A successful later read or link resolution can move ahead of an earlier failing read or capture the other side of a link retarget. Sorting the results only fixes output order. The remaining candidate keeps metadata, canonicalization, and reads serial and parallelizes only BLAKE3 work over bytes already read, using the same hasher. A production implementation would need to reserve actual buffers and workers from the command resource pool, with serial fallback. Neither mmap nor file length is a substitute for streaming to EOF.

The locked npm install has 6,228 canonical regular files totaling 76.5 MB, a filesystem inventory rather than an exact action-input count. Only 61 files are at least 128 KiB; they account for 49.2 MB. In a **CPU-only diagnostic**, 64 KiB serial hash updates were compared with two-thread Rayon updates for blocks of 128 KiB to 1 MiB. The same bounded synthetic payload supplied both sides with the recorded file lengths. The harness checked identical hashes across every length and boundary before timing. Twenty measured pairs yielded **20.43 → 17.41 ms** median (exploratory p95 **20.48 → 17.52 ms**), −3.01 ms paired and no losses. The experiment excludes ordered file reads, actual payload assembly, admission, and production integration. It does not establish a CLI speedup or justify adding those costs for this workload. It leaves open a separate large-file workload where hashing is demonstrably CPU-bound.

| Scenario | Unchanged Struo median / p95 | Native median / p95 | Struo losses |
| --- | ---: | ---: | ---: |
| Jest edit | 797.9 / 821.7 | 181.8 / 183.9 | 20 / 20 |
| Jest unchanged | 563.3 / 595.4 | 180.3 / 184.0 | 20 / 20 |
| Vitest edit | 782.0 / 795.3 | 229.2 / 235.4 | 20 / 20 |
| Vitest unchanged | 533.7 / 536.9 | 228.0 / 231.1 | 20 / 20 |

Milliseconds, 20 pairs per scenario, with exploratory nearest-rank p95. The pinned CLI harness checked all 64 cases and expected cache transitions; native reruns cases and does not produce a portable manifest. This is a baseline/native comparison, not a candidate comparison. Runner probes were not changed.

[Raw evidence](raw.tar.gz) includes the executed fixtures and diagnostic, per-pair CLI output, digest test output, file sizes, and compiler and binary pins.
