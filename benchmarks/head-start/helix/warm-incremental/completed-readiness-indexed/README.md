# Indexed completed-output readiness

This unpublished diagnostic confirms compiler/capture overlap, but it does not
establish warm-edit parity. Inspecting the compiler commands after the run
found that Cargo applies Helix's configuration flags `--cfg tokio_unstable`
and `-C target-feature=-crt-static`, while Struo omits them. Retain these
observations for investigation, not an apples-to-apples performance claim.

Measured on 2026-11-28 with Helix pinned to
`1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, Cargo/rustc 1.99.0, on a
16-CPU, 8 GiB Linux orb. Every measured cell contains 20 observations.

| Leaf comment edits | Cargo median / exploratory p95 | Struo median / exploratory p95 |
| --- | --- | --- |
| Baseline before | 2.285 / 2.485 s | 2.777 / 2.965 s |
| Candidate | 1.642 / 1.744 s | 1.956 / 2.146 s |
| Baseline after | 1.766 / 2.006 s | 2.276 / 2.466 s |

Median paired Struo/Cargo ratios are 1.206, 1.197 and 1.268. Host/history drift
is visible in Cargo's own timings. Sequential blocks cannot isolate the
candidate's causal impact. Neither the raw difference nor the paired ratios
prove parity, especially with the compiler-configuration mismatch.

The candidate uses indexed ancestor and descendant queries when selecting
generated inputs for fresh validation. It also limits pre-capture readiness
hashing to producers with reachable eligible consumers. It retains full source
fingerprinting, generated-output verification and final capture validation.

All 20 candidate leaf logs show the executable compiler starting before library
capture finishes, with a median overlap of 158.429 ms. The input-validation
breakdown and exact overlap observations are in `validation.json`.

Candidate core comment edits measured 1.022 / 1.076 s for Struo against
2.471 / 2.574 s for Cargo. Candidate consecutive no-ops measured
0.026 / 0.028 s against 0.089 / 0.096 s. These observations have the same
configuration caveat as the leaf results.

## Reproduction and limits

`run.sh` records binary checksums, source patches, the initial edited project,
toolchain versions, machine parameters and timestamps. It seeds each block,
alternates tool order on identical source bytes within each edit round, and
follows each edit build with its first no-op. Both tools retain their own
compiler state. Struo versions share state and are not independent replicas.
The changes accumulate comments; this does not measure semantic edits.

Validation checked all 446 timings, 223 successful Struo build logs, 80 edit
patches and all 1,641 raw archive files against their SHA-256 hashes. Every
outlier remains. An earlier disk-capacity failure is retained separately under
`completed-readiness-final-aborted` and excluded from these results. The run
was reseeded after that failure. No high-latency or other-toolchain builds were
measured here. No rendering or other compilation ran during measurements.

A separate forced-queue probe subsequently found that source changes during
admission could associate new bytes with the old prepared action key. This
run predates that fix and the Cargo configuration correction.
