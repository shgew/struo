# CAS encoding and staging diagnostic

The [paired release leaf profile](sandbox-leaf-phases.md) found a 503 ms
median paired gap to Cargo. A separate trace put 151.5 ms of one edited
`hx` build in the CAS streaming pass. This probe separates the main work
in that pass; it does not measure end-to-end savings.

## Inputs and controls

Linux x86_64 orb, Rust 1.99.0 optimized probe with the repository's zstd
and BLAKE3 release libraries. Input: 69,108,472-byte Struo release ELF,
source `5452b869e25d2c044d6decf466908031d3797c8e`, SHA-256
`570405b828184c19958da62c3e4a2b93bd2e851111f10ec141487c787f744614`.
This is a representative ELF, not the measured `hx`. Each run streams
256 KiB chunks through BLAKE3 and optionally into separate raw and zstd
scratch files on the orb workspace filesystem. Timing starts after opening
files and allocating the buffers, and ends after flush and encoder finish.
The probe does not include CAS headers, pipeline scheduling, cache reuse,
`fsync`, or publication. Reversed order every other block. Every compressed
output was decoded and compared against the input outside the timer, and
every stream produced the same BLAKE3 digest.

To rerun, build the pinned release binary with `mise exec -- cargo build
--release --locked --bin struo -j 4`. Compile the probe with `mise exec --
rustc --edition 2021 -O -C panic=abort`, `-L dependency=target/release/deps`,
and `--extern` paths to that build's `blake3` and `zstd` rlibs. The probe
arguments are `INPUT MODE RAW_OUTPUT ZSTD_OUTPUT LEVEL`; the mode names
and invocation order are in the sample files. Outputs are disposable.

## Results

| Operation, eight blocks | Median | Range |
| --- | ---: | ---: |
| Read and hash | 14.37 ms | 11.35–37.65 ms |
| Read, hash and write raw | 32.14 ms | 28.78–58.48 ms |
| Read, hash and write zstd level 1 | 123.22 ms | 120.01–127.26 ms |
| Read, hash and write both | 140.34 ms | 135.54–169.16 ms |
| Read, hash and write both, level −1 | 133.43 ms | 128.21–143.98 ms |

The paired confirmation below writes both files in every case. Level 1 is
the current encoding policy. No application or durability path changed.

| Level, ten blocks | Median | Median paired change from level 1 | Encoded bytes |
| --- | ---: | ---: | ---: |
| 1 | 139.09 ms | 0.00 ms | 25,643,453 |
| −1 | 130.85 ms | −8.13 ms | 28,921,071 |
| −3 | 118.42 ms | −20.62 ms | 32,565,779 |
| −5 | 109.91 ms | −28.13 ms | 35,812,926 |

Encoding dominates this probe; raw staging is a smaller component. Simply
lowering compression gives back about 13–40% of encoded storage for 8–28 ms
of probe savings, before measuring restore, transfer or quota effects.
The earlier [raw-staging experiment](release-helix.md) did not improve paired
leaf wall time. Neither result supports changing the level or dropping
durability.

## Bounded encoder prototype

On the same ELF, a separate 12-pair trial moved the level-1 encoder to a
worker and kept hashing and raw staging inline. It used a one-slot queue
with 256 KiB chunks; at most three handoff chunks can be live, including
the blocked sender and active encoder. Timing includes worker startup,
copies, queue waits and join. The serial probe took 137.67 ms at the
median, versus 112.65 ms with the encoder worker, a paired saving of
24.29 ms (12/12 wins). After each timed run, `cmp` checked the raw bytes
against the ELF and the encoded bytes against an independent serial
reference (encoded SHA-256
`259a40be4a5ad8487533bac6da9b607047f7f41449d0b5b89ed94201f2e2ba28`).

Adversarial review found that the serial probe is not the production
comparator: current admitted streaming already overlaps hashing. Also, the
probe treats a closed channel as end of input and does not model cancellation
or durable publication. A product candidate must replace, not supplement,
the hash worker, retain the existing serial fallback, use explicit successful
EOF after length validation, and keep both resource permits until the encoder
joins. The selected file must still be synced before rename and its directory
synced afterward. Compare through real CAS publication before timing builds
against Cargo. No product candidate was applied.

Fewer than 20 observations per cell: no exploratory p95. Raw samples:
[component costs](cas-cost-probe.tsv), [level sweep](cas-level-probe.tsv),
and [encoder pipeline trial](cas-pipeline-probe.tsv).
The [probe source](cas-cost-probe.rs) is a diagnostic, not product code.
