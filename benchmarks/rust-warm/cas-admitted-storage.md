# Admitted compression and local raw-storage trials

Unpublished optimized CLI builds on the same Linux x86_64 Tuist sandbox
(AMD EPYC, 16 visible CPUs and 16 GiB, ext4 workspace, Rust and Cargo
1.99.0). The pinned before revision is
`18825e2fb4e2ab581b56406a8537d0b75d31b806`. Build it and the same
revision with [this trial patch](cas-admitted-storage-trial.patch) applied
using `mise exec -- cargo build --release --locked --bin struo -j 4`.
The [runner](cas-leaf.py) embeds the before binary in a dependency-free
executable. The input ELF doubles as a mixed-content payload and is
pinned by its SHA-256 in each result file. Each semantic edit changes the
printed round number; outside the timer every invocation checks it and
one byte of the payload. The runner retains each tool's own build state,
uses Cargo's default incrementality, and charges four CPU slots with a
4 GiB Struo memory budget. No remote is configured. The seed and six-round
smoke are not used in the four-slot table.

The baseline can overlap a single encoder worker with its producer.
The candidate allows two native zstd workers, still at level 1, for a
known-size regular output of at least 8 MiB when the producer already
holds a CPU slot and two extra resource permits fit immediately. Each
extra must reserve at least 32 MiB. Otherwise it retains the existing
behavior. The experimental raw variant uses the same candidate binary
with a switch that suppresses local compression for eligible output
capture. That switch and implementation are not part of the product
candidate. It is a local-path trial, not a remote-upload benchmark.

| Four-slot case, 24 blocks | Baseline median / p95 | Two codec workers median / p95 | Raw local median / p95 | Cargo median / p95 |
| --- | ---: | ---: | ---: | ---: |
| No-op | 4.11 / 5.34 ms | 3.93 / 4.67 ms | 3.80 / 5.65 ms | 8.09 / 9.63 ms |
| Semantic leaf | 458.36 / 554.36 ms | 401.29 / 485.38 ms | 385.02 / 543.47 ms | 241.80 / 267.21 ms |

P95 is exploratory nearest rank. Two workers saved **53.28 ms** at the
paired leaf median versus baseline (22/24 wins); Cargo was still
**160.03 ms faster** (24/24). The paired no-op delta was −0.30 ms
(15/24 wins). Raw saved **74.71 ms** versus baseline (21/24 wins),
or **21.91 ms** versus two workers (18/24 wins), with a slower exploratory
leaf p95 than the two-worker trial. Raw remained **141.02 ms slower**
than Cargo at the paired median. The two-slot six-pair fallback control
saved 2.23 ms at the paired leaf median (4/6 wins), with no tail estimate.

## Local disk and remote scope

| Variant | Retained CAS apparent bytes | Allocated bytes |
| --- | ---: | ---: |
| Baseline | 685,516,669 | 685,772,800 |
| Two workers | 687,262,461 (+0.25%) | 687,493,120 |
| Raw | 1,851,312,110 (+170.06%) | 1,851,621,376 |

These are file bytes in the local blob store after the run, not peak
scratch or total workspace bytes. Every variant had 76 retained blobs.
The 25 blobs over 1 MiB per variant matched the seed and edits: on-disk
headers were zstd in both compressed variants and direct file framing
in the raw trial. The absolute disk delta was about 1.17 GB for these
25 unusually large outputs. The policy costs for shorter-lived objects,
smaller files, and long-running eviction are not established.

Raw storage preserves the digest and the existing wire paths. The Tuist
provider can zstd-compress an upload when its server advertises support;
HTTP, Sprites and object-storage providers currently send the logical
bytes without client-side upload compression. The trial added no new
remote compression policy and did not measure transfer behavior. The raw
storage policy is not recommended as a default from this result alone.

Raw samples: [four-slot comparison](cas-admitted-storage-24.json),
[two-slot fallback](cas-admitted-storage-fallback.json).

## Compression-only confirmation after rebase

The stripped candidate and its matched baseline use the same source
revision `efa208114cbb7592dab2e93b65d423cb7fc7151e`, with only the
compression change applied to the candidate. The matching baseline ELF
is the embedded payload for this comparison. The six-pair
[smoke](cas-admitted-final-smoke.json) and 24-pair
[unmatched control](cas-admitted-rebased-unmatched.json) used the older
baseline and showed a no-op penalty. Removing the source mismatch reduced
that apparent penalty from +0.38 ms to +0.024 ms (12/24 wins).

| Matched four-slot case, 24 blocks | Baseline median / p95 | Two workers median / p95 | Cargo median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 3.83 / 4.13 ms | 3.86 / 4.05 ms | 8.12 / 8.74 ms |
| Semantic leaf | 452.32 / 460.15 ms | 396.65 / 400.72 ms | 241.41 / 245.87 ms |

The candidate saved 55.93 ms at the paired leaf median (24/24 wins)
and remained 155.92 ms slower than Cargo (0/24 wins). See the [matched
samples](cas-admitted-matched-24.json). Prior to stripping the raw trial,
untimed traces confirmed the one-worker fallback with two slots and the
two-worker branch with four. On the compression-only revision, the
release CAS suite passed 367 tests, with 9 ignored, including cancellation
under both worker counts, incomplete production and length mismatch.
