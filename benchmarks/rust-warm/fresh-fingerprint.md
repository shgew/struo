# Fresh input fingerprinting after local output capture

Unpublished diagnostic, 2026-11-30 UTC. The [phase profile](cas-post-third.md) measured 15 ms median for the post-capture input fingerprint across 24 semantic Rust leaf edits. It also ruled out consuming output bytes while the linker is still writing: the linker pre-sized and mapped its temporary output before the bytes were final. The candidate leaves each input check in place and changes how one regular-file payload is read, not what is checked or when.

## Reader screen

The [probe](fresh-fingerprint-probe.rs) hashed the stripped Struo `865fcc19467e7c39222f7f9c7adf8089cd3e0b92` release binary (SHA-256 `4ce19084a82d8f2caa0a3eca78aa42ca84eab3596176419580c6dd5debf0a29d`) with the locked BLAKE3 1.8.2 and Rayon libraries from the release build. Compile it with `mise exec -- rustc --edition 2021 -O -L dependency=target/release/deps --extern blake3=PATH_TO_RELEASE_RLIB --extern rayon_core=PATH_TO_RELEASE_RLIB benchmarks/rust-warm/fresh-fingerprint-probe.rs -o /tmp/fresh-fingerprint-probe` and pass the pinned ELF path. The Linux x86_64 Tuist sandbox had AMD EPYC, 16 visible CPUs (four guaranteed), 16 GiB memory, and an ext4 workspace. The probe reads to EOF, includes the file-domain and mode prefix, and checks the same digest for every observation. It rotates and reverses treatment order, discarding the first two blocks. The scoped two-thread rows include pool startup and teardown.

| Reader (24 blocks each) | Median / exploratory p95 | Median paired delta vs baseline (wins) |
| --- | ---: | ---: |
| BLAKE3 `update_reader`, 64 KiB | 15.28 / 15.75 ms | reference |
| Serial, 256 KiB | 10.53 / 10.92 ms | −4.73 ms (24/24) |
| Serial, 1 MiB | 9.62 / 10.01 ms | −5.60 ms (24/24) |
| Scoped two-thread, 1 MiB | 17.43 / 22.68 ms | +2.27 ms (6/24) |
| Scoped two-thread, 2 MiB | 13.21 / 18.13 ms | −2.16 ms (16/24) |

The [raw samples](fresh-fingerprint.tsv) support trialing only the serial 1 MiB path. The reader screen does not measure whole-build impact, concurrent throughput, or resident memory.

## Paired builds

Same Linux sandbox as the screen. Both binaries use base `d358290e947fb7b0f67fb9f85006d8edfe4a0558`, with only the source-buffer and completion-scope change in the final candidate. Build each with `mise exec -- cargo build --release --locked --bin struo -j4` and strip the copies. Run `mise exec -- python3 benchmarks/rust-warm/cas-leaf.py BEFORE AFTER NEW_DIR --rounds 24`. The pinned baseline ELF is also the payload in all three slots. The [final run](fresh-fingerprint-final-24.json) includes binary SHA-256 checksums, Cargo/rustc 1.99.0 identity, execution order, and raw times. It kept independent warm states and verified the expected round-dependent output after each build. Struo limits were four CPU slots, 4 GiB memory and 2 GiB managed state; Cargo used four jobs and its default incremental compilation. No remote cache was used.

| Case (24 blocks) | Before median / p95 | Candidate median / p95 | Cargo median / p95 | Candidate median paired delta vs before / Cargo |
| --- | ---: | ---: | ---: | ---: |
| No-op | 3.85 / 4.34 ms | 3.86 / 4.70 ms | 8.05 / 8.58 ms | −0.002 / −4.14 ms |
| Semantic leaf | 360.24 / 365.57 ms | 352.84 / 360.94 ms | 223.31 / 229.06 ms | −7.22 / +128.94 ms |

P95 is exploratory nearest rank. The candidate wins 23/24 leaf and 12/24 no-op pairs against before, and 0/24 leaf and 24/24 no-op pairs against Cargo. The no-op median is flat and the candidate's exploratory p95 is 0.36 ms higher than before. The [initial run](fresh-fingerprint-initial-24.json) saved 4.74 ms per paired leaf (22/24 wins), but its broader scope could enable speculative generated-output hashing. It was rejected in review and is not the final change.

The final reader retains the default path unless a regular source is at least 1 MiB and its existing reservation is at least 16 MiB. The permit is scoped to fresh source fingerprinting after execution, not generated-output verification. No worker or additional permit is acquired. Tests cover short reads, interruption, terminal read errors, matching baseline digests and Unix special mode bits, and a final-byte change without a size or mode change. The test for the larger admitted read failed on the old reader. These measurements do not establish gains for Helix, macOS or Windows, or concurrent-build throughput.

## Exact shipping source repeat

Clippy required an equivalent rewrite of the reservation predicate. The new stripped binary differed, so the same command was rerun against the same baseline ELF in fresh independent states. The [shipping run](fresh-fingerprint-shipping-24.json) identifies both binaries and retains every observation. Candidate production and test source: `a6828e6dfa84678c1bcf92ac5b8cd90df4389183`.

| Case (24 blocks) | Before median / p95 | Shipping median / p95 | Cargo median / p95 | Shipping median paired delta vs before / Cargo |
| --- | ---: | ---: | ---: | ---: |
| No-op | 3.89 / 4.20 ms | 3.79 / 3.98 ms | 8.06 / 8.39 ms | −0.11 / −4.25 ms |
| Semantic leaf | 353.68 / 356.67 ms | 350.73 / 355.37 ms | 221.59 / 227.30 ms | −3.38 / +129.15 ms |

The shipping binary wins 20/24 leaf and 14/24 no-op pairs against before, and 0/24 leaf and 24/24 no-op pairs against Cargo. The repeat supports a small leaf win, not a consistent no-op improvement against the previous Struo binary. P95 remains exploratory nearest rank.
