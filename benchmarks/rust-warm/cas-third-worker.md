# A third admitted CAS compression worker

Unpublished synthetic Rust leaf experiment, 2026-11-29 UTC. Both optimized
binaries use Struo `0b8ba5c7ad9f591143709a6a82fe097a0153b4ad`, with only the
compression/admission patch applied to the candidate. Build with `mise exec
-- cargo build --release --locked --bin struo -j 4` and strip both copies.
The paired runner was `mise exec -- python3 benchmarks/rust-warm/cas-leaf.py
BEFORE AFTER NEW_DIR --rounds 24`. It embeds the same pinned baseline ELF
in each variant, keeps independent local state, and checks the executable's
round-dependent output on every build. Cargo and rustc are 1.99.0. The
Linux x86_64 Tuist sandbox used AMD EPYC (16 visible CPUs, four guaranteed),
16 GiB memory and an ext4 workspace. Struo's limits were four CPU slots,
4 GiB memory, and 2 GiB managed compiler state; Cargo used four jobs and its
default incremental compilation. No remote cache was used.

| Case (24 blocks) | Before median / p95 | Candidate median / p95 | Cargo median / p95 | Candidate paired delta vs before / Cargo |
| --- | ---: | ---: | ---: | ---: |
| No-op | 3.93 / 4.49 ms | 3.98 / 4.45 ms | 8.25 / 8.77 ms | −0.004 / −4.27 ms |
| Semantic leaf | 352.47 / 358.05 ms | 342.12 / 348.84 ms | 213.55 / 218.87 ms | −10.17 / +129.08 ms |

P95 is exploratory nearest rank. The candidate wins 24/24 leaf and 12/24
no-op pairs against before, and 0/24 leaf and 24/24 no-op pairs against Cargo.
The [same-binary control](cas-third-aa-24.json) had a −1.49 ms paired
leaf difference between its Struo slots and a +137.73 ms paired leaf gap
versus Cargo. One sampled control edit logged 191 ms in rustc and 66 ms
in local output capture; those are not phase medians. The reported gaps
are for this payload and host, not a comparison to historical runs with
different embedded ELFs.

The candidate uses three native zstd workers only for regular files of at
least 32 MiB and when a fourth CPU/memory permit is immediately available.
Denial preserves the two-worker path and does not evict idle caches. The
prior SDK method remains unchanged. The [initial trial](cas-third-trial-24.json)
saved 9.58 ms (24/24), but its SDK and resource admission behavior were
rejected in review; it is not the tested candidate. The corrected
[24-block run](cas-third-final-24.json) retains all samples and binary
checksums. The [three-slot fallback](cas-third-fallback-6.json) saved
1.03 ms at the paired leaf median (3/6 wins), with no tail estimate.

These runs do not measure concurrent graph throughput, peak RSS, or Helix.
They do not change the output format, digest, durability order, or the
policy for reading and validating fresh inputs.
