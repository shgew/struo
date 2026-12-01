# Release Helix leaf edit phase comparison

Six alternating semantic leaf-edit pairs on a 16 GiB Linux x86_64 Tuist
sandbox. Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, normalized by
[`helix.py`](helix.py). Cargo and rustc 1.99.0, four job slots per tool,
independent worktrees and local caches, 2 GiB retained local execution state
for Struo. Struo release-profile source `5452b869e25d2c044d6decf466908031d3797c8e`,
binary SHA-256 `570405b828184c19958da62c3e4a2b93bd2e851111f10ec141487c787f744614`.
The newer full seed did not complete, so this diagnostic uses the prior
release binary known to seed. It is not a measurement of current main.

Both seeds and all 12 timed builds produced an `hx` that accepted its
current version alias. Paired source hashes matched. Cargo included
`--timings`; its unit times are rounded to 10 ms. Struo used timestamped
session events. Their clock origins differ slightly, and the reported
inter-compiler difference can reflect both rounding and metadata overlap.
The Cargo post-compiler value is the wall-time residual, including timing
report generation; it does not isolate executable publication.
These six diagnostic pairs are not pooled with the earlier runs and do not
provide an exploratory p95.

To regenerate the diagnostic on a host with the pinned Rust and fetched
Helix dependencies, run `mise exec -- python3
benchmarks/rust-warm/sandbox-leaf-profile.py <helix-checkout> <struo-binary>
<new-work-directory>`. The script records Cargo's units and the path to
each Struo session alongside the paired wall observations. The retained
phase totals were transcribed separately from the historical session events;
the raw Struo sessions and phase reducer are not included. Future reruns
isolate user configuration and record the tool versions without recording
successful subprocess output.

| Leaf interval | Struo median | Cargo median | Median paired Struo minus Cargo |
| --- | ---: | ---: | ---: |
| End to end | 2,074.1 ms | 1,563.4 ms | +503.0 ms |
| Before library compiler | 258.4 ms | 70.0 ms | +188.4 ms |
| Library compiler | 1,133.9 ms | 1,050.0 ms | +81.1 ms |
| Between compiler units | 31.1 ms | 0.0 ms | +31.2 ms |
| Binary compiler | 425.9 ms | 430.0 ms | −1.1 ms |
| After binary compiler | 212.9 ms | 15.7 ms | +196.6 ms |

The largest measured segment difference was after binary rustc. Struo
took a median 174.0 ms from process exit to the executable capture event;
capture itself logged 173 ms. Startup was nearly as large. Medians of
separate phase differences do not sum to the median paired wall gap.

Cargo [uplifts the executable by linking or copying it](https://github.com/rust-lang/cargo/blob/5f94df4789f005f9a352888e8355ffc645b7ed0e/src/compiler/mod.rs#L676-L699).
[rules_rust declares the link output directly](https://github.com/bazelbuild/rules_rust/blob/5d40f133884051b9a823937884ec62aac3abfe79/rust/private/rustc.bzl#L1382-L1391)
and leaves publication to Bazel. Neither mechanism justifies substituting
mutable workspace files for immutable CAS content. Struo currently hashes
a regular output to check CAS reuse, then on a miss opens it again for
admitted streaming publication. A separate traced semantic edit confirmed
two read-only opens of `hx`: the hash/reuse pass held the file open for
18.1 ms and the streaming pass for 151.5 ms. The encoded scratch-file
`fsync` took 6.4 ms. The binary recognized the new alias. These intervals
include trace overhead and are not estimates of a patch's savings. They
put the main capture cost in streaming, not the first hash or `fsync`.
Isolate encoding and staging before changing the shared path; the previous
raw-staging shortcut did not improve paired leaf wall time.

- [Paired samples and phase attribution](sandbox-leaf-phases.json)
