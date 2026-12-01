# Remaining Helix build costs

The cache patch improves fresh restores by about 10% on shaped network
profiles, but does not reach native warm-edit parity. Cargo remains the
performance bar. The figures below measure unpublished local executables;
the original diagnosis follows for context.

## Measured cache optimizations

The implementation negotiates wire-level availability batches, releases
individual metadata slots when their requests finish, and batches output
publication within the existing transfer, memory and staging budgets. It
preserves eviction checks, content verification and publication ordering.

Median of three runs at 150 ms RTT and unlimited bandwidth:

| Scenario | Baseline Struo | Patched Struo |
| --- | --- | --- |
| Fresh restore | 29.690 s | 26.823 s |
| Warm leaf edit | 14.908 s | 14.435 s |
| Warm core edit | 15.702 s | 15.678 s |

The fresh restore makes 1,069 requests instead of 1,226. Leaf edit requests
fall from 73 to 51 and core requests from 171 to 124, without reducing the
number of compiled targets. Warm timing changes remain mixed: the loopback
leaf median regresses 5.6%, despite fewer requests. The earlier batching-only
pilot did not improve high-latency fresh restores; the final patch includes
the admission fix as well.

A subsequent Cargo phase, using the same prepared commit, toolchain, paths,
dev profile and edits, measures 16.670 s fresh, 1.505 s for a warm leaf edit
and 2.247 s for a warm core edit. Patched Struo takes 8.459 s fresh at
40 ms / 200 Mbit/s, but 26.823 s at 150 ms. Its loopback warm edits still
take 6.767 s and 9.110 s. The native phase follows the Struo matrix rather
than interleaving with it, and three runs do not establish statistical
equivalence. Keep Cargo's incremental compilation enabled in comparisons.

All 72 measured Struo builds have the expected compile counts (fresh zero,
leaf two, core eight) and no HTTP 5xx. Edit transfer totals match within each
pair; three fresh pairs differ by 45–80 bytes out of 19.6 MiB. Both mixed
client/server version controls restore without root-graph compilation.
The admission regression fails on the baseline and passes with the patch.
CAS tests pass (362 passed, nine ignored), clippy and formatting pass, and
the cache CLI ShellSpec suite passes all 36 examples.

See the [full matrix](cache-optimization/RESULTS.md),
[native comparison](cache-optimization/NATIVE.md),
[individual samples and provenance](cache-optimization/summary.json),
[validation](cache-optimization/validation.json), and
[runtime patch](cache-optimization/source.patch). Raw archives retain the
drivers and logs. The video and earlier Cargo matrix still describe the
previous CI artifact; this experiment does not update their numbers.

## Original diagnosis

Struo loses local edit time chiefly because it does not reuse rustc's mutable
incremental state. High-latency restores have a separate cost: hundreds of
metadata requests, dependency-ordered validation, and synchronous publication.
Prioritize reducing cache round trips while retaining eviction checks. Matching
Cargo's incremental edits needs an explicit compiler-state ownership policy.

## Local compiler reuse explains most of the gap

Three controlled rounds, with the same comment edit for each tool and a local
Struo cache only:

| Edit | Cargo, incremental on | Cargo, incremental off | Struo |
| --- | --- | --- | --- |
| Leaf | 2.303 s | 7.481 s | 8.701 s |
| Core | 3.244 s | 12.289 s | 13.128 s |

These are medians. Struo spent 0.53–0.65 s outside compiler/build-script
process intervals across the six edit builds. Output capture accounted for
0.35–0.52 s summed across actions; captures can overlap other processes.
Optimizing scheduling and copying alone cannot recover Cargo's incremental
advantage. A no-change build took Cargo 84 ms and Struo 191 ms in this run.

We also compiled a small library after a comment edit, retaining its prior
incremental state, then deleted the state and compiled the identical final
source with the identical command and paths. Both `.rlib` and `.rmeta` hashes
changed. This demonstrates state-dependent artifact bytes, not semantic
miscompilation. Hidden mutable state cannot share an ordinary deterministic
action identity without a recovery policy. Keep incremental compilation
disabled until we define keyed state snapshots or a separate local-only
stateful execution mode.

## High latency magnifies metadata dependencies

From the main matrix's second repetition at 150 ms RTT:

| Scenario | GETs | HEADs | PUTs | Total |
| --- | --- | --- | --- | --- |
| Fresh | 547 | 679 | 0 | 1,226 |
| Leaf edit | 825 | 741 | 20 | 1,586 |
| Core edit | 826 | 759 | 43 | 1,628 |

The fresh build downloads 19.6 MiB but takes 29.97 s. Its median wall-time
slope between 50 and 150 ms corresponds to 192.2 added request-RTT stages.
Even perfect packing of 1,226 single-RTT requests into the current eight
transfer lanes needs about 23 s at 150 ms, before handshakes and local work.

A remote hit first fetches an action record, checks its referenced content,
then reads discovered-input data to validate it. Dependencies repeat this
ordering down the graph. Baseline HTTP availability checks issue individual
HEAD requests, not one wire-level batch. Admission reserves permits for a
whole chunk until its slowest member finishes, which can leave capacity idle.

Do not remove availability checks: remote eviction must turn a missing
artifact into a cache miss. Downloading every output instead would sacrifice
the deferred-restoration transfer savings. The proxy logs lack keys and target
identities, so we cannot attribute each individual request to a call site.

## Publication adds measured edit latency

In a separate two-round experiment, all builds started with identical warm
local artifacts and the same seeded shared cache. At 50 ms RTT and unlimited
bandwidth:

| Edit | Read-write builds | Read-only builds | Paired saving |
| --- | --- | --- | --- |
| Leaf | 8.902 / 8.864 s | 6.315 / 6.311 s | 2.587 / 2.553 s |
| Core | 11.008 / 11.459 s | 9.843 / 9.938 s | 1.165 / 1.521 s |

Read-only mode reduced leaf requests from 73 to 5 and core requests from 171
to 35, with no uploads. It keeps local writes but stops contributing results
to other jobs. It is a useful diagnostic and an existing opt-in setting,
not an equivalent replacement for a read-write cache.

Publication waits for output blobs, action records, discovered-input variants,
and their index updates. Several stages reprobe content that earlier stages
already published. Generic output publication also awaits blobs sequentially.
All of this can delay dependency completion despite best-effort error handling.

## Recommended next work

1. Reduce metadata round trips: add real batched availability where supported,
   and combine retrieval of immediately needed validation blobs with their
   availability check. Preserve lazy outputs and missing-content fallback.
2. Remove publication duplication and permit head-of-line blocking. Use the
   existing transfer, memory and staging budgets; do not bypass admission or
   detach uploads without a bounded drain before exit. Measure each change.
3. Design local incremental compiler state separately. Define action identity,
   locking, eviction, state-loss recovery and whether outputs can enter the
   shared cache before adding compiler flags.

The experiment above measures batching, publication and admission changes.
Combining validation-data retrieval with availability checks and designing
safe incremental compiler-state ownership remain follow-up work.

## Evidence and controls

[investigation.json](investigation.json) contains individual timings, process
interval summaries, request counts, checksums and provenance.
[investigation-raw.tar.gz](investigation-raw.tar.gz) contains the drivers,
logs, requests and hash-probe evidence, excluding credentials and build outputs.

We used the same unpublished CI binary as the main matrix, source revision
`d60d86f9b32b8663c81ba9e0dc943dcdc5c5baa7`, Rust 1.99.0, the pinned Helix
revision, and a 16-CPU, 8 GiB Linux orb. Setup matched the matrix, but remained
uncommitted. Compare timings within each experiment, not across dates or
experiments; transfer amounts also differ from the fresh-checkout scenarios.

For publication isolation, we restored local and remote cache snapshots before
each measurement, outside the timer. Restoring runtime directories invalidated
the watcher's filesystem subscriptions and caused nine-second barrier timeouts
in initial trials. We discarded those trials and set `STRUO_CHANGE_TRACKER=0`
for both modes. The retained trials contain no watcher failures, HTTP 5xx,
or unexpected compiler misses: leaf edits rebuilt two targets, core edits eight.

Newer main commits at inspection time changed pipe-drain/upload ordering and
Apple behavior. They do not add Rust incremental state or wire-level HTTP
availability batching. This report diagnoses the exact benchmark binary.
