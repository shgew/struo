# Admitted CAS publication comparison

This measures the actual local CAS producer, not a Helix build. Both variants
reserve two workers and enter `put_produced_pipelined_sized` with the same
input and declared length. The baseline uses the admitted BLAKE3 worker.
The candidate moves the level-1 zstd encoder to that worker and hashes on
the producer. Both stage raw and encoded files and publish a new entry.

2026-11-29 UTC, Linux x86_64 6.1.155+ Tuist sandbox, 16 logical AMD EPYC
CPUs, 16 GiB RAM, ext4 workspace, Rust 1.99.0. Baseline source
`d9fadb99fd04a68c234c87d8a3975cc7a93839f6`. Both probes were built with
`mise exec -- cargo build --release --locked -p struo-cas --example
cas-publication-probe -j 4`, with the [probe](cas-publication-probe.rs)
temporarily copied to `crates/struo-cas/examples/cas-publication-probe.rs`.
Each probe took the same 73,588,992-byte baseline Struo release ELF (SHA-256
`147140c9e14d7990d59e388963ee8d3ef7eba9f9679398dc38a8ea49923b1328`) and a
scratch parent on the sandbox workspace disk. Probe binary SHA-256:

- Baseline: `8649a7f27693ec14dc279d49a1c7b95bcb08168cbb0e9afd2a8f31a6271caa99`
- Candidate: `e8b5c7c9b0262cc4c83f083f0b25a19aa7b4d7c65b1f3a3a23c3d14264ce2fc8`

After one unmeasured pair, run 24 pairs, reversing order every round. Each
invocation gets a fresh CAS. The timed path includes encoded staging,
worker join, file sync, rename, and directory sync. Outside the timer the
probe checks the digest, restored bytes, and return of both permits.

| Admitted worker | Median | Exploratory nearest-rank p95 | Range |
| --- | ---: | ---: | ---: |
| Hash | 150.64 ms | 151.65 ms | 149.39–152.01 ms |
| Encode | 123.64 ms | 127.46 ms | 122.70–129.43 ms |

The encoder saved 26.83 ms at the paired median (24/24 wins). A separate
untimed `strace -f -y -e trace=fsync,rename,renameat,renameat2` confirmed
the selected zstd file was synced, renamed into the shard, and the shard
directory was then synced. No reuse hit, one-slot fallback, or concurrent
build was timed; the result does not establish a leaf-build speedup.

[Raw paired samples](cas-publication-pairs.tsv) list round, variant,
nanoseconds, and digest in execution order.

## Synthetic Rust leaf versus Cargo

On the same sandbox, [the runner](cas-leaf.py) built a dependency-free
binary embedding the pinned baseline ELF as data. Each edit changed the
printed round number, and each invocation checked that number and one
byte of the payload. Both Struo binaries were built with `mise exec --
cargo build --release --locked --bin struo -j 4`. Candidate CLI SHA-256:
`0078c728a47a38c1ffc195f430a314846bae6ee6d8db14d429b2bda6b5cf6cd4`.
The candidate changes only the admitted CAS producer on the pinned base.
The runner uses independent local state, Cargo's default dev incrementality,
and four slots per tool. It rotates the three variants in six-round blocks.

| Case, 24 rounds | Hash worker median / p95 | Encoder worker median / p95 | Cargo median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 3.48 / 3.76 ms | 3.49 / 3.91 ms | 7.68 / 8.04 ms |
| Semantic leaf | 464.24 / 474.45 ms | 444.60 / 449.07 ms | 230.09 / 233.22 ms |

P95 is exploratory nearest rank. The candidate saved 20.53 ms at the
paired leaf median, winning 24/24 against Struo and 0/24 against Cargo
(213.27 ms slower at the paired median). The paired no-op delta was
+0.001 ms versus baseline, with 12/24 wins. Separate `prctl` traces of an
additional four-slot edit showed the expected hash and encoder worker,
respectively. Neither worker started in the one-slot trace; in that
six-pair control the candidate was 0.33 ms slower at the paired leaf
median (3/6 wins), with no tail estimate. This synthetic workload isolates
one executable publication; it does not cover multi-target throughput.

Samples: [24 measured rounds](cas-leaf-synthetic-24.json),
[six-round smoke](cas-leaf-smoke-2.json),
[one-slot control](cas-leaf-synthetic-inline.json).

## Helix release seed

The unchanged baseline ELF above was also run on the pinned Helix revision
`1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, normalized by `helix.py`, with
jemalloc preloaded, `build_script_jobs = 1`, managed state capped at 2 GiB,
and `--cpu-limit 4 --memory-limit 4GiB`. After 195.6 s, session
`01a22884-b70b-7112-a136-cd69ae725f5d` exited 2: generated input
`.struo/out/libc-0.2.186/build` was reported changed during
`cargo_helix_stdx:rustc`. No warm pairs were run and no validation was
relaxed. The CAS result is not a substitute for the Helix comparison.
