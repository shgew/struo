# Fresh-cache replay against mbx

This run compares an unpublished two-fix Struo candidate with its exact main
baseline and released mbx 2.0.0. See `execution.status`, `summary.json` and
`RESULTS.md` for the final outcome. Smoke and diagnostic observations are not
part of the five-round measurement population.

## Question and scope

Build Helix's `hx` dev binary with debug information disabled and automatic
grammar downloads disabled, identically for all tools. Each observation starts
with a fresh checkout and no outputs or tool cache. Each cached tool restores
its own independent base seed from tmpfs to root disk. Restore time and build
time are recorded separately; their sum is also summarized. This is local
fresh-consumer restoration, not warm-local editing or cloud/network caching.

## Pinned inputs and reproduction

- Struo base: `1325ae6a71c19b4bcce8b2b53996ff16f2c4c2bd`, fetched main when
  this isolated experiment began. The candidate adds only `source.patch`.
- `pins.json` identifies both normal release executables and mbx. The runner
  checks the selected binary before every timed invocation.
- Helix upstream: `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`.
  `fixture.bundle` preserves the exact setup, leaf/core comment commits,
  semantic version-output change and revert. `setup.patch`, `term.patch`,
  `core.patch` and `semantic.patch` expose their contents.
- `meta.json` records the machine, toolchain, build command and fixture refs.
  Rust/Cargo 1.100.1, dev/debug=0, Linux dependencies prefetched, native
  incremental defaults retained. Struo uses the local cache provider and
  default resource policy, without managed local execution state.
- `run.py` records the exact build commands and filtered environment. Native
  and mbx build `cargo build --locked -p helix-term --bin hx`; Struo builds
  `cargo_helix_term_bin_hx`.
- Baseline and candidate are built in release mode, without timing
  instrumentation. No compilation, rendering or profiling runs alongside the
  measurements. `pre-timing-host.txt` records the host after disposable Struo
  compilation artifacts were removed.

The preceding `2026-12-04-1325ae6a-fresh-replay` attempt completed 70 builds
but triggered mbx's default disk-pressure eviction policy. Its evidence stays
separate. Before this rerun, 22,930 entries of inactive historical data were
copied to tmpfs, hash/mode/timestamp-verified, then removed from their original
disk locations. Cargo dependencies and the active measurement paths stayed in
place. `relocation-before.json` records the data for restoration after timing.
The intermediate `fresh-replay-headroom` attempt retained 38 successful builds
but crossed the threshold during a core edit. Its driver stopped before the
next timed observation by withdrawing the seed directory; the copy failure
and samples remain. That attempt is not the final comparison.

For this final rerun, an additional 50,641 entries of inactive global Cargo
sources were losslessly archived on the workspace volume and independently
extracted and hash/mode/nanosecond-timestamp-verified before removing originals
from the root disk. The benchmark uses a different, unchanged Cargo dependency
directory. The first archive-format check lost timestamp precision and did not
remove originals; the accepted POSIX PAX archive preserves it. The preservation
manifest records both the archive hash and the restoration obligation.

No tool cache-policy overrides apply. The runner requires mbx's threshold
plus one billion bytes before each build; the verifier checks after-build free
space and rejects disk-pressure eviction messages. Inactive data in tmpfs
occupies host memory; no process-memory claim follows. Restore the inactive
data and global Cargo sources, with verification, after timing.

To repeat, clone `fixture.bundle` at the `SOURCE` path configured in `run.py`,
provide the three pinned executables and prefetched Linux dependencies, and
use a new results directory with fresh snapshots. The exact executed order is
`bash execute.sh`: three seed builds, nine smoke observations, eight semantic
controls, then five alternating rounds. Each round includes empty-output,
no-cache Cargo at the base plus all three cached tools across three scenarios.
The work/cache directory is disposable and removed before every observation.

## Correctness and limits

Every build must succeed, execute `hx --version`, embed the exact expected
eight-character commit, return the expected semantic marker state and execute
`hx --help`. Help output is compared across tools for each source case. Semantic
change and revert are independently checked against empty-output Cargo. Struo
session logs retain action hits/misses, expansions and materialization events.

These checks do not establish whole-editor correctness, compiler equivalence,
dependency/compiler-option/removed-source control coverage or peak memory.
Dependency acquisition before seeding is excluded; each tool's complete empty
cache seed-build cost is retained, including acquisition it performs itself.
Snapshot copying, compressed archive size estimation and compression duration
are retained separately from build time. No upload/download cost is measured.
OS caches are not flushed. Native incremental defaults and tools' own default
cache-maintenance policies remain enabled. Five observations support medians
and ranges, not a build p95 or parity claim. Compare tools within this run;
different host/storage placement prevents absolute comparisons with old runs.

## Evidence

- `samples.jsonl`: every seed, smoke, correctness and main observation.
- `raw/`: command output, executable help output and losslessly compressed
  Struo session logs for each observation.
- `validation/`: baseline failing regressions, new-source test/lint/build
  results and dependency preparation logs. Old warm-edit test counts do not
  cover this candidate.
- `source.patch`: isolated product changes and three regression tests.
- `INPUT-SHA256SUMS`: inputs frozen before timing.
- `python3 verify.py`: regenerate medians/ranges and trace counters; require
  all 50 main observations plus output and semantic controls to succeed.

No animation, commit, push or merge is performed by this benchmark.
