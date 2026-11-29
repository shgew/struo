# Zstd codec screen after admitted encoder overlap

The [paired CAS publication run](cas-publication-pairs.md) found that
overlapping compression with production saved 20.53 ms at the paired
median of synthetic Rust leaf edits. In a separate syscall trace of the
encoder variant, the stream read through close took 117.4 ms, versus
13.0 ms for the preliminary reuse hash read. This screen asks how much
time remains in the codec itself. It does not measure CAS or a Rust build.

## Method

2026-11-29 UTC, Linux x86_64 6.1.155+, AMD EPYC orb, ext4 workspace,
system zstd CLI 1.5.5 (Struo's locked library is 1.5.7). All variants used
the same 69,108,472-byte Struo release ELF from source
`5452b869e25d2c044d6decf466908031d3797c8e`, SHA-256
`570405b828184c19958da62c3e4a2b93bd2e851111f10ec141487c787f744614`.
Run `python3 benchmarks/rust-warm/cas-codec-screen.py ELF --scratch DIR`
on a quiet host with scratch on the same filesystem. The runner drops
one warm-up block, then measures 24 blocks, rotating and reversing
variant order. It times encode and single-thread decode separately,
including their subprocess overhead and writes to disk. Every decoded
file is compared byte for byte with the input outside the timer. No CAS
framing, digesting, raw staging, reuse, explicit sync, or publication is
timed. The two-worker variant uses `-T2 -B1M`.

| Variant | Encode median / exploratory p95 | Encode paired Δ (wins) | Decode median / exploratory p95 | Decode paired Δ (wins) | Encoded bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Level 1 | 122.15 / 125.70 ms | reference | 50.61 / 51.91 ms | reference | 25,676,141 |
| Level 1, two codec workers | 55.04 / 57.19 ms | −67.22 ms (24/24) | 50.59 / 52.24 ms | −0.22 ms (15/24) | 25,717,959 (+0.16%) |
| Level 1, no literal compression | 96.47 / 97.74 ms | −25.99 ms (24/24) | 42.03 / 44.77 ms | −8.63 ms (24/24) | 29,479,673 (+14.81%) |
| Fast 1 | 99.28 / 104.62 ms | −22.83 ms (24/24) | 43.44 / 45.56 ms | −7.21 ms (24/24) | 28,915,722 (+12.62%) |
| Level 1, minimum match 6 | 126.06 / 128.18 ms | +4.11 ms (0/24) | 51.85 / 52.66 ms | +1.23 ms (3/24) | 24,932,808 (−2.90%) |

P95 is exploratory nearest rank; paired deltas are variant minus the level-1
observation in the same block. [Raw samples](cas-codec-screen.tsv) retain
every measured variant in execution order.

Do not promote the size tradeoffs from a single ELF. The two-codec-worker
result motivates checking whether the producer and its existing admitted
helper can share the encoding work. The CLI setup is not a product design:
adding two codec workers to the current producer path would oversubscribe
the existing two-slot admission. A product trial would need to bound codec
memory, keep its workers joined and preserve successful EOF, digest, and
durable publication. It would also need actual CAS, restore, and concurrent
build measurements before treating the isolated gain as a build speedup.
