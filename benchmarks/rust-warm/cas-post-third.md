# Output capture after the third codec worker

No production change from this screen. The current 1 MiB zstd job size
remains the best supported choice for level-1 capture with three workers.

## Pinned build and phase profile

2026-11-30 UTC, Struo `865fcc19467e7c39222f7f9c7adf8089cd3e0b92`, built with
`mise exec -- cargo build --release --locked --bin struo -j 4` and stripped.
Same Linux x86_64, AMD EPYC, 16 GiB Tuist sandbox and four-slot configuration
as the [previous trial](cas-third-worker.md). Run `mise exec -- python3
benchmarks/rust-warm/cas-leaf.py BINARY BINARY NEW_DIR --rounds 24` for the
[same-binary control](cas-post-third-aa-24.json). The executable output was
checked after every build. The two Struo slots had independent warm state and
used the same embedded ELF as Cargo. The `after` slot was 127.93 ms slower
than Cargo on the median paired leaf edit (0/24 wins) and 4.51 ms faster on
no-ops (24/24 wins).

| Case (24 blocks) | Struo before median / p95 | Struo after median / p95 | Cargo median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 3.88 / 4.55 ms | 3.73 / 4.56 ms | 8.11 / 8.57 ms |
| Semantic leaf | 342.33 / 354.10 ms | 342.17 / 350.13 ms | 213.33 / 219.04 ms |

In the `after` state’s 25 compiling session logs (seed plus 24 edits),
the medians were 192 ms for `local command finished` and 56 ms for
`captured action output locally`, using their `duration_ms` fields. Output
capture completion to `session finished` took 25.34 ms median, using event
timestamps. These are Struo phase timings, not Cargo phase differences.

Excluding the seed, the 24 logged leaves spent 15 ms median in the fresh
input fingerprint itself. From `captured action output locally` to the
`revalidated workspace action inputs` event took 15.62 ms median; the next
interval to `local execution state ready` took 0.44 ms. The interval from
state ready to `finished declared action phases` took 1.56 ms, followed by
7.69 ms to session finish. These are independent medians. Moving or
removing the fresh fingerprint would leave changes during capture unchecked.

A separate semantic edit (round value 24 to 25) rebuilt and printed
`25:127` with the shipped binary. Trace the build with `strace -f -y -e
trace=openat,ftruncate,mmap,rename,renameat,renameat2,lseek` to inspect file
publication apart from the timed runs. The linker resized a temporary file
to 62,120,728 bytes, then mapped it `PROT_READ|PROT_WRITE` and `MAP_SHARED`.
Full length is therefore not evidence that any prefix is final, nor do
mapped stores produce observable append boundaries. The declared binary
output has no readiness event; the Rust target kind's existing compiler
metadata readiness applies to a separate library output, not this binary.
Do not start durable CAS publication from a growing file or assume that a
path appearing before command success certifies immutable bytes.

## Codec-only screen

Run `python3 benchmarks/rust-warm/cas-codec-screen.py BINARY --scratch DIR
--job-sizes` on the same ELF. System zstd CLI 1.5.5, three workers and
compression level 1 for each job size. This is not the locked product
library or the CAS path. One warm-up block was discarded; 24 subsequent
blocks rotated and reversed order, and each decoded file passed `cmp`.

| Job size | Encode median / p95 | Paired encode delta vs 1 MiB (wins) | Decode median / p95 | Encoded bytes |
| --- | ---: | ---: | ---: | ---: |
| 512 KiB | 38.92 / 42.80 ms | +1.08 ms (3/24) | 48.26 / 48.87 ms | 25,928,556 |
| 1 MiB | 37.38 / 39.59 ms | reference | 48.34 / 49.02 ms | 25,903,136 |
| 2 MiB | 37.56 / 38.78 ms | −0.12 ms (13/24) | 48.24 / 48.83 ms | 25,893,779 |
| 4 MiB | 39.28 / 47.19 ms | +1.85 ms (3/24) | 48.33 / 49.20 ms | 25,889,714 |

All p95 values are exploratory nearest rank. The near tie at 2 MiB does
not justify increasing the buffer size. The smaller and larger options lost
most pairs. The [raw samples](cas-post-third-job-sizes.tsv) are separate from
the timed builds. This screen does not measure whole-build impact, scratch
I/O, or resource use under concurrent capture.
