# Kotlin startup diagnostic: Mockito-Kotlin

This is a local optimization experiment, not a Head Start social result or a
comparison with Gradle. It builds Mockito-Kotlin's production JVM module using
Struo's public `kotlin_jvm_library` and `java_import` target kinds.

## Results

Measured on 2026-11-28 in a 16-CPU Linux orb with approximately 8 GiB of visible
memory, JDK 17.0.21.1 and Kotlin 2.4.21. The project is Mockito-Kotlin 6.1.0,
revision `29a7a996b29c83cfd4c08b5f2f85c88728640da2`, with **20 production Kotlin
files and 1,998 lines**. It is a real library module, larger than the previous
240-method synthetic fixture, but not a large Android application.

| Mode | Warm-edit median | Exploratory p95 | Maximum |
| --- | ---: | ---: | ---: |
| Stateless Struo | 4.1710 s | 4.4862 s | 4.4862 s |
| Previous incremental Struo | 3.9662 s | 4.2459 s | 4.3010 s |
| Optimized incremental Struo | **3.4043 s** | **3.6434 s** | 3.7184 s |

Each mode has 20 observations. The optimized median is **14.2% lower than the
previous incremental path** and **18.4% lower than stateless Struo**. The
compiler-command trace median fell from 2.3145 s to 1.7485 s. These are ratios
of medians, not a guarantee for other projects.

All 60 measured edits and three seeds succeeded. After every build, a separate
JVM executed the edited function and checked its result. Both incremental
variants retained the checked unrelated class throughout all 20 edits.
Session logs confirm one actual compiler execution per measured edit, not an
action-cache hit. The native correctness probe separately covers removals,
dependency changes with preserved timestamps, compiler options, executable
manifests and cold/warm JAR equality.

## What changed

The short-lived BTA JVM stops at first-tier JIT compilation rather than spending
startup time on higher-tier compilation. Dependency JAR snapshots are reused
only when a streaming SHA-256 of the current archive matches the recorded
signature. Missing snapshots are rebuilt. Directory classpaths are always
snapshotted again. State ownership, admission, input validation and failure
recovery are unchanged; no background compiler daemon was introduced.

An isolated adapter profile before the change measured roughly 431 to 454 ms
in dependency snapshot construction on no-op invocations. First-tier JIT alone
reduced three adapter invocations from 1.010 to 1.330 s to 0.837 to 0.844 s.
Those small sequential profiles guided the change; the table above comes from
the separate alternating public-target experiment.

## Method and limitations

- Each mode has its own checkout, home, local CAS and retained compiler state.
  Downloads and seeds are excluded from the warm-edit summary.
- Every round changes the same existing non-inline function body: the
  `createInstance(KClass)` overload returns the round number for `Int`, while
  retaining its original behavior for other types. These are semantic edits,
  not comments. Production sources are otherwise unmodified.
- The first edit introduces the conditional; subsequent edits change its
  constant. Each mode receives identical source content within a round.
- Mode order rotates each round. The harness checks behavior and retained
  classes outside the build timer. It does not restore snapshots between edits.
- The change tracker is disabled. Only local cache traffic is used, with no
  latency or bandwidth shaping. No other builds or renders ran during timing.
- Both Struo executables are unpublished debug builds with CLI debug symbols
  stripped. They use the same Rust build profile. This is not a release result.
- The compiler is Kotlin 2.4.21, not the upstream Gradle build's Kotlin 2.1.20.
  The JDK is 17 with JVM target 11. Pinned upstream dependency versions are
  Mockito 5.20.0 and coroutines 1.10.2; SHA-256 checks precede compilation.
- This builds the production module only, not upstream Gradle, tests,
  documentation or publishing. It establishes neither Gradle parity nor
  all-toolchain performance. A 20-sample nearest-rank p95 is exploratory.
- All outliers remain. The initial seeds include support downloads/helper
  compilation, so their timings are not clean compiler-startup comparisons.

KotlinPoet JVM releases were investigated first but hit Kotlin 2.4.21
compatibility errors. Mockito-Kotlin 6.1.0 was selected because its production
sources build without compatibility patches. A failed smoke probe initially
called a different overload than the one being edited; the corrected harness
checks the actual edited overload. Neither failed smoke attempt contributes
to these results.

## Reproduce and inspect

Run on an otherwise idle Linux machine with the repository's mise toolchain:

```sh
mise exec -- python3 benchmarks/head-start/mockito-kotlin/startup.py \
  --before /absolute/path/to/previous-struo \
  --after /absolute/path/to/optimized-struo \
  --runs 20 --results /new/path/to/results
```

The results destination must not exist. The harness clones the pinned project,
checks downloaded artifacts, adds the same build manifest to each independent
checkout, and removes only its disposable temporary directory after completion.

Retained evidence:

- [Metadata](results/meta.json): date, versions, project revision, machine,
  source hashes, manifest, dependency hashes and executable checksums.
- [Timings](results/timings.json), [summary](results/summary.json) and
  [validation](results/validation.json), including all measured outliers.
- [Executed harness](results/startup.py), raw CLI outputs under `results/raw/`
  and [session logs](results/session-logs.tar.gz).
- [Before source](results/before-source.patch.gz) and
  [after source](results/after-source.patch.gz), relative to the recorded
  [Struo base revision](results/struo-base.txt). The after patch contains
  runtime/compiler sources; the before snapshot also includes then-current
  unrelated tracked work. Neither represents a published release.

The executables were built with the recorded [rustc wrapper](results/strip-cli-rustc.sh)
and `cargo test -p struo-cli -p struo-frontend --test local_execution_state
--test kotlin_local_state -- --test-threads=2` through mise, with
`RUSTC_WRAPPER` pointing to that executable wrapper. The wrapper strips only the
CLI's debug symbols. Preserve a binary and its source snapshot before changing
the implementation when repeating this before/after experiment.

## Remaining orchestration overhead

Investigated on 2026-11-28 using the same optimized executable and project.
The original 20 optimized edits spend a median **1.656 s outside the compiler
command**, almost half of the 3.404 s wall time. Timestamp intervals from their
retained session logs give this breakdown:

| Phase | Median |
| --- | ---: |
| Analysis/discovery through completion of support actions | 0.930 s |
| Prerequisite restoration and preparation before compiler launch | 0.290 s |
| Compiler adapter JVM command | 1.749 s |
| Post-command validation and output publication/capture | 0.288 s |

Startup, graph setup, finalization and time outside the session account for
roughly another 0.15 s. These are independent medians, not additive samples.
The compiler-command interval includes the adapter, snapshotting and JVM startup,
not just Kotlin's compilation work. The analysis interval is **not a measurement
of Starlark interpreter time**.

A fresh control run reproduced a **3.362 s median over five untraced edits**,
with 1.629 s outside the compiler command. Two no-op builds took 1.360 and
1.353 s. All seven semantic edits, including the two separately traced edits,
passed the JVM return-value check. These controls retain the earlier limitations:
unpublished debug Struo, change tracker disabled, local cache only, no Gradle
comparison or network shaping. Five new samples do not establish a tail latency.

### Confirmed causes

1. **Version discovery starts JVMs again on warm edits.** Process tracing shows
   `kotlinc -version`, `java -version` and `javac -version` before compilation.
   The Kotlin launcher itself starts Java twice, so discovery starts four JVMs
   before the actual compiler adapter JVM. Five untraced standalone controls
   per command, in rotating order, measured medians of **0.847 s**, **0.013 s**
   and **0.050 s**, respectively. Their roughly 0.911 s combined cost is
   consistent with the analysis interval, but is not an in-build causal timing
   or a measured optimization speedup. Host command memoization shares results
   within an invocation; these version queries are not persistently cached.

2. **Compiler support is expanded into a large directory classpath.** Thirteen
   support artifacts contain **32,676 files, 1,355 directories and 179,373,314
   bytes**. The filesystem trace shows four complete metadata walks of those
   trees per edit: two before the compiler and one in each post-command
   validation. Before the compiler there are 68,088 `statx` and 5,422
   `getdents64` calls; each later validation has 34,044 and 2,711. A cached
   directory digest avoids hashing unchanged contents, not walking metadata.

3. **Ordered prerequisite restoration checks pending inputs twice.** The
   compiler action uses the default ordered semantics. Prerequisite restoration
   first restores selected pending results individually, then requests required
   outputs whose available-input records still say unmaterialized. In ordered
   mode the reusable-input shortcut is disabled, so these support outputs enter
   both paths. The trace's two pre-command walks match this control flow.
   This is distinct from the two post-command checks that guard publication.

The two generated-input safety checks total a median **0.283 s** in the original
20 edits. Actual source revalidation totals about 3 ms and JAR capture about
1 ms. Resource admission reports zero waits in the fresh warm-edit sessions;
state reservation and input preparation report approximately 1 ms each in the
representative session. Those are not the dominant costs here.

### Optimization candidates from the investigation

- Persist version probes against complete declared compiler/JDK identities,
  including compiler payloads, not just launcher scripts or version strings.
  The generic cached-host-command API already tracks declared file contents
  and environment, but currently lacks merged-stderr output, which these
  version queries use. Extend that generic contract rather than special-case
  Kotlin in Rust.
- Deduplicate prerequisite restoration with matching path **and expected
  digest**, preserving overlapping-output and producer-repair behavior. This
  belongs in the shared runtime and can benefit other toolchains.
- Evaluate retaining support artifacts as JAR files instead of extracting
  thousands of files. This needs a generic verified-download action and a
  native compatibility/performance check of the BTA classpath. It is a
  candidate, not an established speedup. Keep fresh input checks around output
  publication; do not treat the pre-command watcher snapshot as evidence that
  inputs stayed unchanged while the compiler ran.

These were recommendations from the initial investigation. The follow-up below
implements and measures the first two. Retaining support as JARs remains a
candidate. Subtracting profiling intervals alone does not prove a speedup.

### Reproduce the profile

On an idle Linux machine with `strace` installed:

```sh
mise exec -- python3 benchmarks/head-start/mockito-kotlin/profile.py \
  --binary /absolute/path/to/optimized-struo \
  --samples 5 --results /new/path/to/overhead
```

The harness seeds a disposable workspace, runs untraced no-op/edit controls,
checks each edited return value, then traces separate semantic edits. Current
runs also collect standalone version probes after the build measurements.
The retained [executed harness](overhead/profile.py) predates that addition;
the retained [version controls](overhead/version-probes.json) were collected
separately with the same isolated home/XDG settings and tools.

Evidence: [metadata](overhead/meta.json), [all timings](overhead/timings.json),
[phase analysis and individual samples](overhead/phases.json),
[support tree counts](overhead/support-trees.json),
[support syscall counts](overhead/support-syscalls.json),
[process trace](overhead/process.trace.gz), [filesystem trace](overhead/filesystem.trace.gz)
and individual session logs alongside them. Phase analysis uses the original
20 optimized sessions, ordered by UUIDv7 and paired with their successive timed
rounds, plus the five fresh edit sessions. Coarse phases are timestamp
differences; fine validation/capture metrics overlap those phases and must not
be added again. Traced runs took 6.446 and 7.488 s because tracing perturbs
execution. They establish process identities and syscall counts, **never the
latency numbers above**.

## Cached discovery and prerequisite reuse

Measured on 2026-11-28, against the preceding optimized incremental executable,
using the same pinned project, compiler, JDK and machine described above.

| Mode | Warm-edit median | Exploratory p95 | Maximum |
| --- | ---: | ---: | ---: |
| Before these two optimizations | 3.3648 s | 3.6001 s | 3.6617 s |
| Cached discovery and prerequisite reuse | **2.2957 s** | **2.4111 s** | 2.5069 s |

The median fell **31.8%**, saving **1.0691 s per edit**. The nearest-rank p95
fell **33.0%**. This is a new alternating 20-pair run, not a comparison of
samples collected in separate sessions. Both changes are enabled together;
the experiment does not isolate their individual speedups.

All 40 measured edits passed a JVM return-value check and retained the checked
unrelated class. The seed builds are excluded. Each measured build actually
invokes the compiler adapter; this is not replay of a previous edited result.
These remain unpublished debug builds with the tracker disabled and local
cache only. No remote-cache latency/bandwidth profile or native Gradle baseline
was measured, so this does not establish Gradle parity or an all-toolchain win.

### Changes and safety boundaries

- `host_cached_command` now observes directory contents and supports merged
  stderr. Its persisted entries distinguish stream selection and checked-exit
  policy. Kotlin's ordinary installed-tool probes declare compiler and JDK
  distribution trees, not just launcher files. Compiler/runtime payload edits,
  environment changes and added/removed files invalidate discovery. Custom
  tool locations, opaque JVM overrides and unknown layouts keep uncached probes.
- Shared prerequisite restoration reuses a completed restoration only when the
  pending output's last digest matches the required digest and paths are
  independent. Its first pass keeps its original order. Ordered actions omit
  the final pass only when every remaining required input is reusable and no
  producer repair has been registered. Otherwise the complete original final
  batch remains. Both post-command validation passes are unchanged.

The restoration change is toolchain-neutral. Cached directory discovery is a
generic primitive; automatic version-probe adoption in this change is Kotlin/JVM
only. Other target kinds can use the same primitive with complete declared
inputs, but were not benchmarked here.

### Profile confirmation and checks

Session logs for these same 20-pair samples show the following independent
medians. The compiler command includes its adapter and JVM startup.

| Phase | Before | After |
| --- | ---: | ---: |
| Analysis/discovery and support actions | 0.925 s | 0.015 s |
| Prerequisite restoration/preparation | 0.286 s | 0.146 s |
| Compiler adapter JVM command | 1.728 s | 1.713 s |
| Post-command checks/publication/capture | 0.286 s | 0.284 s |
| Wall time outside the compiler command | 1.633 s | 0.585 s |

The separate after-change process trace contains exactly two process launches:
Struo and the compiler adapter JVM. No version-probe JVM starts. The filesystem
trace confirms **one pre-command support-tree walk instead of two**, with
34,044 `statx` and 2,711 `getdents64` calls. Each of the two post-command checks
still has the same complete walk. This removes duplicate work without removing
the publication safeguards. Traced durations are not benchmark timings.

An additional five untraced edits have a 2.313 s median and all seven profile
edits, including the two separately traced edits, pass the JVM behavior check.
Two untraced no-ops took 0.437/0.436 s. These small controls are diagnostic,
not a new p95 estimate. The initial seeds took 13.253 s before and 16.731 s
after. They include downloads/helper compilation and initial discovery hashing;
they do not establish a controlled cold-start regression or improvement.

Verification: 133 shared CLI action tests, 6 CLI local-state integration tests,
6 frontend local-state contract tests, 4 Kotlin local-state tests, 3 cached-host
command tests and 9 Kotlin prelude tests pass. Coverage includes changed
compiler/runtime payloads, same-size edits with preserved mtime, stream/exit
policy partitioning, mismatched digests and repair that restores an older input
in either restoration pass. Formatting and whitespace checks pass. The entire
workspace test suite was not rerun for this change.

### Reproduce and retained evidence

```sh
mise exec -- python3 benchmarks/head-start/mockito-kotlin/startup.py \
  --before /absolute/path/to/before-struo \
  --after /absolute/path/to/after-struo \
  --runs 20 --modes before after --results /new/path/to/orchestration
```

The default mode list still includes the stateless control. Explicitly selecting
`before after` reproduces this narrower experiment without that third mode.

See [summary](orchestration/summary.json), [all timings](orchestration/timings.json),
[metadata](orchestration/meta.json), [executed harness](orchestration/startup.py),
raw CLI outputs under `orchestration/raw/` and
[session logs](orchestration/session-logs.tar.gz). See also the
[20-pair phase analysis](orchestration/phases.json),
[verification record](orchestration/validation.json), and after-change
[profile timings](orchestration-profile/timings.json),
[process summary](orchestration-profile/process-summary.json),
[support syscall counts](orchestration-profile/support-syscalls.json),
[process trace](orchestration-profile/process.trace.gz) and
[filesystem trace](orchestration-profile/filesystem.trace.gz). Metadata includes date,
machine, exact project revision, source/dependency hashes, manifest, binary
checksums and limitations. The before executable is the prior experiment's
after executable, with the same recorded checksum.

The [before](orchestration/before-source.patch.gz) and
[after](orchestration/after-source.patch.gz) source snapshots apply to the
[recorded base](orchestration/struo-base.txt). The before snapshot is copied
from the preceding experiment; the after snapshot includes the current runtime,
compiler and regression-test sources, including earlier unpublished work.
Both use Rust 1.99.0 and the same debug profile. Build through mise with
`RUSTC_WRAPPER` pointing to the retained
[CLI-symbol stripping wrapper](orchestration/strip-cli-rustc.sh):

```sh
mise exec -- cargo test -j 1 -p struo-cli -p struo-frontend \
  --test local_execution_state --no-run
```

The retained wrapper changes only the CLI's debug-symbol stripping, not its
optimization level. These are local edits, not published releases.

## JAR-based support: reducing the remaining orchestration cost

Measured on 2026-11-29, with the preceding cached-discovery/prerequisite-reuse
executable as the before control. This is another alternating 20-pair run on
the same pinned Mockito-Kotlin module, not a comparison of independent runs.

| Metric | Extracted support | JAR support |
| --- | ---: | ---: |
| Warm-edit median | 2.2353 s | **1.8508 s** |
| Exploratory nearest-rank p95 | 2.2507 s | **1.8877 s** |
| Maximum | 2.2603 s | 1.8921 s |
| Median outside compiler command | 0.5774 s | **0.1588 s** |

The median fell **17.2%**, saving **0.3845 s per edit**. Exploratory p95 fell
**16.1%**. Median orchestration time outside the adapter command fell **72.5%**.
Use this run's before values, not the preceding run's slightly higher numbers.
All 40 timed semantic edits pass the actual JVM return-value check and retain
the checked unrelated class. Every timed session reports a compiler cache miss
and two post-command input validations.

### What changed, and what stayed

Managed Kotlin/JVM compilation now consumes its 13 checksum-pinned support JARs
directly. They total **70,373,773 bytes**, replacing **32,676 files**, 1,355
directories and 179,373,314 expanded bytes. Compiler state compatibility
explicitly records the new layout, so state from the expanded layout is reset.

The generic `download_file` action streams and verifies bytes through the same
bounded downloader as archive extraction, but publishes the verified regular
file atomically without expanding it. Failed checksum validation leaves an
existing output untouched. Authentication, staging admission, byte limits and
download deadlines remain in effect. The primitive is toolchain-neutral;
automatic adoption here is Kotlin/JVM support only.

Both fresh input checks around publication/capture remain. The separate
filesystem trace shows just **13 support `statx` calls** before compilation and
13 in each post-command validation, with no support directory enumeration.
The preceding extracted-support trace has 34,044 `statx` and 2,711 `getdents64`
calls in each of these phases. This is less data to validate, not skipped
validation or a watcher assumption.

| Phase, independent medians from these 20 pairs | Before | After |
| --- | ---: | ---: |
| Analysis/discovery and support actions | 0.0143 s | 0.0141 s |
| Prerequisite restoration/preparation | 0.1449 s | 0.0049 s |
| Compiler adapter JVM command | 1.6570 s | 1.6930 s |
| Post-command checks/publication/capture | 0.2821 s | 0.0052 s |

JAR-based loading costs slightly more inside the adapter JVM in this sample,
but the filesystem savings more than offset it. Independent medians need not
sum. Per-check generated-input durations round below the session log's
millisecond precision; they are not zero work. Startup and finalization now
dominate the roughly 159 ms outside the compiler command.

An additional five untraced profile edits have a 1.8764 s median, with no-ops
at 0.1520/0.1487 s. All seven profile edits, including separately traced edits,
pass their JVM checks. The process trace still contains only Struo and the
adapter JVM. The native compiler contract probe passes edits, removals,
dependency bytes changed with preserved timestamps, option changes, entrypoint
manifests, untouched-class retention and warm/cold JAR-byte equality with the
new classpath layout.

### Reproduce and inspect

Run the same `startup.py` command above with `--modes before after --runs 20`,
using the previous after executable as the before control and a new results
destination. The after executable was built with Rust 1.99.0, the retained
CLI-symbol stripping wrapper and:

```sh
mise exec -- cargo test -j 1 -p struo-cli -p struo-frontend \
  --test local_execution_state --test kotlin_local_state
```

Selecting only CLI/frontend here preserves the baseline's Cargo feature
unification. A separate core-test build is not the measured executable.
There were no concurrent builds, tests or renders during the benchmark/profile.

Retained evidence: [summary](jar-support/summary.json),
[all timings](jar-support/timings.json), [metadata](jar-support/meta.json),
[phase samples and formulas](jar-support/phases.json),
[executed harness](jar-support/startup.py), raw CLI outputs in `jar-support/raw/`,
[session logs](jar-support/session-logs.tar.gz),
[before source](jar-support/before-source.patch.gz),
[after source](jar-support/after-source.patch.gz),
[source base](jar-support/struo-base.txt),
[build wrapper](jar-support/strip-cli-rustc.sh),
[verification record](jar-support/validation.json), and the separate
[profile timings](jar-support-profile/timings.json),
[support sizes](jar-support-profile/support-trees.json),
[support syscall counts](jar-support-profile/support-syscalls.json),
[process summary](jar-support-profile/process-summary.json),
[process trace](jar-support-profile/process.trace.gz) and
[filesystem trace](jar-support-profile/filesystem.trace.gz).

These are still unpublished debug-build, tracker-disabled, local-cache results,
not Gradle/Cargo parity or a remote-cache latency/bandwidth comparison. Seeds
took 16.5214/12.0965 s and include downloads, helper compilation and initial
discovery hashing; they are not a controlled cold-start comparison. Traced
durations are excluded from timing claims. All samples and outliers remain.
Changes are local, uncommitted and unpushed.

Verification: **194 targeted tests pass**, along with the native compiler
correctness probe, strict library Clippy, formatting and whitespace checks.
The full workspace suite was not run. Strict CLI Clippy remains blocked by
function-length lints in `restore_with` (106/100 lines) and `build_receipt::load`
(102/100 lines), neither changed in this optimization. The verification record
above retains commands, individual test totals and test/lint/native-probe logs.
