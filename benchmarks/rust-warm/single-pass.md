# Rust dependency traversal diagnostic

**Decision: do not ship this candidate as a build-speed improvement.** It
removed one transitive dependency walk during Unix Rust target analysis, but
Helix did not get faster. The implementation and regression check are retained
as an [experimental patch](single-pass-source.patch), not active code.

The `before` Struo revision was `04f309f4836a599325cc924bf2b306d97687a413`;
`after` was the same revision plus the patch. Both were built with
`mise exec -- cargo build --locked --profile bootstrap --bin struo -j 4`.
The patch keeps first-seen input order. On Windows, the original proc-macro
artifacts still count as inputs, but only the staged directories are added to
the compiler's proc-macro search path. The patch changes neither runtime
validation nor resource admission.

| Case | Struo before median / exploratory p95 | Struo after median / exploratory p95 | Cargo median / exploratory p95 |
| --- | --- | --- | --- |
| No-op | 0.0614 / 0.0794 s | 0.0616 / 0.0798 s | 0.0791 / 0.1015 s |
| Warm semantic leaf edit | 6.440 / 6.791 s | 6.395 / 7.041 s | 1.928 / 2.199 s |

The median within-round after/before ratio was **1.010** for no-ops and
**1.012** for edits. After won 8/20 no-ops and 9/20 leaf pairs. The median
paired leaf delta was **+75.2 ms** even though the difference between the
two independent leaf medians was negative. Against Cargo, the after/Cargo
paired median ratio was 0.770 for no-ops (18/20 wins) and 3.314 for edits
(0/20 wins). Exploratory p95 is nearest rank; this is not an equivalence test.

## Method and verification

- [Raw samples and binary checksums](single-pass-helix.json) retain all 120
  timed invocations and three seeds. Seed times are excluded from the summary.
- All three variants use Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, Rustc
  and Cargo 1.99.0, independent live worktrees, local caches and the default
  Struo watcher. Order rotated over all six permutations, with two extra
  rounds. No network shaping. Twenty edit pairs have matching source hashes.
- Every round replaces the long version flag in `helix-term/src/args.rs`
  with a novel equal-length alias and runs the produced binary with that
  alias outside the timer. An older binary cannot recognize the next alias.
  The common setup disables grammar downloads and dev debug info, and removes
  the two Helix `rustflags` that Cargo honored but this Struo did not. This is
  a controlled Linux build fixture, not unmodified upstream Helix.
- All 40 Struo no-ops ran zero local action commands. Both Struo binaries
  ran four commands on all 40 edits, including both build scripts and two
  compiler commands. The median longest command per edit was 5.142 s before
  and 5.114 s after. Cargo retained native incremental state; neither Struo
  binary had the shared managed-state integration.
- The regression check failed before the implementation and passed after.
  All 59 Rust-matching frontend prelude tests passed on Linux, including
  simulated Windows search-path assertions. An adversarial review traced the
  ordered action inputs for both compile call sites and found no production
  behavior regression. It flagged toolchain reporting and the unpaired
  summary; the paired rollup above was recomputed from the raw samples.
- The earlier harness reported tool versions from its caller, not the
  timed directories. Follow-up probes from all three worktrees confirmed
  Rust/Cargo 1.99.0 as selected by the original `mise exec` override. There
  were no Cargo configuration overrides in the Cargo home or the benchmark
  directory's ancestors. The revised harness forces the pin, checks tools
  inside each worktree, isolates Cargo config, and uses complete blocks.

To run the revised harness, fetch Helix's locked Cargo dependencies using
Rust 1.99.0 first. Build the two Struo binaries from the pinned revision with
and without the patch, then run:

```sh
mise exec -- python3 benchmarks/rust-warm/helix.py \
  /path/to/helix /path/to/struo-before /path/to/struo-after \
  /path/to/new-work-directory /path/to/results.json
```

Allow at least 5 GiB free disk for three builds and their caches. Each run
needs a new work directory. The old 20-round run is not silently pooled with
the revised harness's runs.

## Same-binary control

The revised harness ran one complete six-round block using the same pinned
Struo `before` binary in both Struo slots. All 36 timed builds and three
seeds passed, with matching tool versions and source hashes. All 12 Struo
no-ops ran zero commands, and all 12 Struo leaf builds ran four commands.
See [control samples](harness-aa.json).

The identical binaries still measured a median paired difference of +3.46 ms
on no-ops and -82.3 ms on leaf edits. The magnitude of the leaf difference is
comparable to the candidate's +75.2 ms. This control illustrates variability;
with six rounds it cannot establish a noise bound or prove equivalence. It
does not change the decision to withhold a candidate with no demonstrated gain.
