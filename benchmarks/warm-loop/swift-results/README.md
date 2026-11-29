# Direct Swift warm loop

This is a local developer-loop diagnostic, not a remote cache benchmark.
Each mode gets an independent checkout and cache. One untimed seed warms
each mode. A round applies the same semantic edit to every mode, checks the
result, then checks a no-op. Mode order rotates. Wall time includes the build
command, not source edits, program execution, or evidence collection. The
Struo tracker is off to expose action and planning costs. Each timing cell
uses 20 samples and reports an exploratory nearest-rank p95; no outliers
were removed.

The baseline and fixture come from `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`.
On macOS the fixture builds two Swift dependencies and an executable that
imports Foundation. Each round changes one dependency body and the entry
point; the built executable must print the expected value. Native SwiftPM
builds the same sources as an end-to-end control, not a compiler-mode match:
the manifest selects Swift 6 language mode, and native explicit-module
planning, compiler flags and link pipelines can differ.

On Android the harness uses Swift 6.3.2, its matching Android SDK, and NDK
27.3.13750724 on x86_64 Linux. It cross-builds for AArch64 Android API 28,
checks the exported wrapper's call target and the callee's return constant
in disassembly, and checks for static Swift runtime linkage. This is an
artifact check, not runtime validation on an Android device. The harness
rewrites the sample's greeting using the attribute syntax accepted by the
pinned compiler. The native arm does not perform Struo's extra C++ runtime
packaging step.

## Reproduce

Run on macOS with Xcode 26.6 (17F113), Apple Swift 6.3.3, and Python 3:

```sh
python3 benchmarks/warm-loop/swift.py --native --rounds 20 \
  --fixture fixtures/apple_explicit_modules --result /tmp/struo-apple-pairs \
  /path/to/baseline/struo /path/to/candidate/struo
```

Run on Linux after installing the pinned Swift, Android SDK and NDK and
setting `ANDROID_NDK_HOME`:

```sh
python3 benchmarks/warm-loop/swift.py --android --native --rounds 20 \
  --fixture crates/struo-frontend/prelude/examples/swift-android-library-minimal \
  --result /tmp/struo-android-pairs /path/to/struo
```

## Reviewed macOS run, 2026-11-29

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Published Struo baseline | 2.976 / 3.044 s | 2.023 / 2.099 s |
| Reviewed Struo candidate | 2.764 / 2.846 s | 1.807 / 1.846 s |
| Native SwiftPM | 0.615 / 0.682 s | 0.290 / 0.300 s |

The reviewed patch improves Struo's edit median by 7.1% and its no-op
median by 10.7%. Neither result reaches native parity. The [reviewed
archive](reviewed-explicit.tar.gz) contains all 120 timed runs and three
seeds, release executable checksums, session traces and checked outputs.
The release candidate uses the same published baseline plus the change to
explicit-module path observations. It does not consume unpublished
incremental-state or cached-command APIs.

In a published baseline smoke trace, a no-op spent about 1.1 seconds from
graph build entry until the first cached action completion. The gap after
the cached executable scan until the first module completion was about
0.5 seconds. Both are inclusive intervals, not isolated measurements of
toolchain hashing or planner evaluation. Neither interval includes a
compiler process on that no-op. This run does not justify weakening SDK
fingerprints or either fresh input validation.

### macOS deferred-plan profile, 2026-11-29

The [profile archive](apple-profile-04f309f4.tar.gz) records the initial
two-round smoke run and a separately sampled no-op on release Struo
`04f309f4836a599325cc924bf2b306d97687a413` with the same Xcode and fixture.
The executable scan contained 1,731 occurrences under lexical toolchain
roots, representing 1,383 unique normalized paths. The two library scans
each contained 32 such occurrences representing 29 paths. Deduplicating
only within each plan can remove 354 probes without dropping the first
observation of any path or weakening nonlexical alias checks.

The sample also shows the shared tree fingerprint walk in target analysis:
one worker spent 320 of 1,303 samples there and a sibling spent 320 waiting
on the same lookup. These overlap and are not additive. This is a single
sampled execution, not a median or a comparison against native SwiftPM.

### Rejected lexical-path deduplication

Both Struo arms are optimized release builds. The baseline is `04f309f4`;
the candidate adds only per-plan lexical host path deduplication and
avoids an extra normalization. The [paired archive](apple-dedup-pairs-04f309f4.tar.gz)
contains the patch, executable checksums, checked outputs, session logs,
and all 120 timed runs.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo main | 2.871 / 3.188 s | 1.825 / 1.962 s |
| Deduplication candidate | 2.862 / 3.080 s | 1.844 / 2.004 s |
| Native SwiftPM | 0.663 / 0.742 s | 0.299 / 0.321 s |

The change passed all 26 Apple module tests on Linux and all three
explicit-module Shellspec examples on macOS. The edit median moved by
less than 0.4% and the no-op median regressed by 1%. This candidate was
not retained in the prelude.

### Argument-remapping trial, before the shared baseline

Only 534 of the 15,772 command arguments in the executable scan referenced
the scan cache. The candidate skips the replacement loop for the others.
Both release arms build `04f309f4`, with only the remapping change in the
candidate. See the [paired evidence](apple-remap-pairs-04f309f4.tar.gz).

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo main | 2.734 / 3.048 s | 1.789 / 2.046 s |
| Remapping candidate | 2.551 / 2.679 s | 1.563 / 1.625 s |
| Native SwiftPM | 0.613 / 0.642 s | 0.291 / 0.306 s |

The candidate improves the edit and no-op medians by 6.7% and 12.6%,
respectively, on this baseline. This run does not measure the later
shared incremental optimizations. Native remains faster in both cases.

### Argument remapping on the shared baseline

The [shared-baseline evidence](apple-remap-pairs-3944091b.tar.gz) repeats
the three-arm comparison using optimized builds of
`3944091b345d977f61d31f628f0a245d58c8977b` with and without the patch.
It retains all 120 timed runs, three seeds, action session logs, checked
outputs, and the macOS validation transcript.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo shared baseline | 2.636 / 2.859 s | 1.642 / 1.861 s |
| Remapping candidate | 2.436 / 2.650 s | 1.428 / 1.597 s |
| Native SwiftPM | 0.649 / 0.700 s | 0.294 / 0.344 s |

The improved medians are 7.6% and 13.0%, respectively. The planner still
rewrites every affected argument and rejects unresolved scan artifacts.
The macOS explicit-module integration suite passed all three examples,
including header invalidation, cached restore, and native Xcode integration.
Native SwiftPM remains faster in both phases on this fixture.

### Immutable prelude reuse remeasure on macOS

The [macOS paired archive](apple-prelude-reuse-pairs.tar.gz) compares
optimized `568ba9ab00f44850843102764e04e85c63143a0e` and
`5452b869e25d2c044d6decf466908031d3797c8e`. The only executable source
change is shared immutable prelude reuse. Both binaries were built in the
same sandbox with Rust 1.99.0. The fixture and benchmark were unchanged.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo before prelude reuse | 2.968 / 3.410 s | 1.757 / 2.079 s |
| Struo with prelude reuse | 3.164 / 3.544 s | 1.803 / 2.112 s |
| Native SwiftPM | 0.808 / 0.933 s | 0.386 / 0.463 s |

This run found no Apple speedup: the medians were 6.6% and 2.6% slower
with reuse, respectively. Native also ran slower than on the previous
sandbox, so do not compare absolute times across runs or infer a general
regression from this one run. All 120 timed builds produced the expected
executable output.

### Combined resolver baseline on macOS

The [paired archive](apple-combined-resolver-pairs.tar.gz) compares
optimized Struo `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` with native
SwiftPM in 20 rounds. All 80 timed builds printed the expected result.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo main | 5.543 / 6.214 s | 4.582 / 5.070 s |
| Native SwiftPM | 0.645 / 0.698 s | 0.302 / 0.316 s |

The unchanged fixture includes a SwiftPM graph declaration in addition to
the direct Apple targets. Both `/tmp` and `/private/tmp` failed during the
Struo seed with `native configuration aliases are unsupported: /tmp`.
The measured run used private benchmark and temporary directories under
the runner's home instead. The fixture and compiler flags did not change.
This is a current-baseline comparison, not an A/B test of the resolver.

In a separate [cache-hit profile](apple-combined-resolver-profile.tar.gz),
resolver expansion accounted for 806 main-thread samples, including 706
in two joins on confined host commands. The SDK tree fingerprint appeared
in 334 analysis-worker samples. The samples come from one run; don't add
counts from different threads or treat them as steady-state timings.

### Resolver and compiler attribution after the confinement fix

The [raw archive](apple-resolver-attribution-0aa7a51f.tar.gz) pins release
Struo `0aa7a51fde2ef170a376d99332df41231f13ff4e`, Xcode 26.6 (17F113),
and Apple Swift 6.3.3. Build with `CARGO_PROFILE_RELEASE_DEBUG=0 mise exec --
cargo build --locked --release -j 4 -p struo-cli`. Use the reproduction
command above with one Struo binary and place `TMPDIR` and the result
directory under the runner's home. All 80 timed builds on the unchanged
fixture passed executable-output checks.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo with the declared SwiftPM workspace | 6.089 / 6.447 s | 5.040 / 5.673 s |
| Native SwiftPM | 0.713 / 0.747 s | 0.338 / 0.346 s |

In these logs, the median interval from session start to Starlark target
analysis was 3.150 s on edits and 3.115 s on no-ops. None of the 20 Struo
no-ops launched a declared local command. Warm edits launched four Swift
driver commands, including dependency scans, with a median summed duration
of 918 ms. This is process time, not an estimate of compiler CPU time.

A separate four-round diagnostic removed only the unused `native` workspace
declaration and `Package.swift`, retaining the direct Apple actions and
output checks. Medians were 2.827 s on edits and 1.796 s on no-ops; the
pre-analysis interval was 36 and 35 ms, respectively. The diagnostic is
not a paired speedup measurement. On one unchanged-fixture no-op, 966
main-thread samples were in resolver expansion, including 861 across two
confined host-command joins. SDK-tree fingerprinting was present with and
without the workspace declaration (400 and 395 analysis-worker samples),
and in a separate native Xcode explicit-module no-op (438 samples, no
declared local commands). These sampled counts overlap and aren't additive.

Selecting the SwiftPM workspace by its `native` alias exercised the
uncacheable `swiftpm-manifest` action. On the second invocation it took
2.880 s to execute, and no declared compiler actions ran. This is distinct
from the confined configuration probes seen when building `Main`. The
archive retains the unsuccessful direct selection attempt as well as the
working alias, and includes the direct-only fixture declaration.

### Baseline after selective resolver loading

The [paired archive](apple-selective-resolver-1acf1903.tar.gz) pins release
Struo `1acf1903a3bf8775c3a5dcf4903a24586e94e6af`, which includes the
embedded built-in export index and selective built-in resolver loading.
The run used the unchanged fixture on Xcode 26.6 (17F113) and Apple Swift
6.3.3. All 80 timed builds in 20 paired rounds passed the output checks.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo with the declared SwiftPM workspace | 5.290 / 5.590 s | 4.382 / 4.524 s |
| Native SwiftPM | 0.619 / 0.643 s | 0.295 / 0.311 s |

The median interval from session start to target analysis was 2.728 s on
edits and 2.682 s on no-ops. No no-op launched a declared build command.
On edits the median summed duration of declared Swift driver commands was
748 ms, including scans. The earlier release baseline ran on a different
sandbox, so these numbers do not isolate the effect of the startup patches.

### Rejected serialized dependency scanner shortcut

Swift's [driver](https://github.com/swiftlang/swift-driver/blob/7d6b844f0c2497a997770a11536598b187066be9/Sources/SwiftDriver/ExplicitModuleBuilds/ModuleDependencyScanning.swift#L148-L161)
loads and validates prior scanner state for incremental scans. Before
changing Struo's explicit-module action, a [compiler probe](swift-scan-shadow-probe.tar.gz)
tested whether those flags suffice when a previously absent header appears
earlier on the include path. With Swift 6.3.2 on Linux x86_64, a fresh
scan selected the new header. A scan loading and validating the serialized
state returned exit status 0 with the old header still in its JSON, while
printing an unexpected-variant error to stderr. Both scans started with
an empty module cache at the same path. Reproduce with `swiftc
-scan-dependencies -wmo -module-name Main main.swift -I high -I low
-module-cache-path cache -o scan.json`, using absolute paths. Seed without
`high/leaf.h` and pass `-dependency-scan-cache-path <cache-file>` and
`-serialize-dependency-scan-cache` through `-Xfrontend`. Then add
`high/leaf.h` and compare a fresh scan with one using the same cache file
and `-load-dependency-scan-cache` and `-validate-prior-dependency-scan-cache`.
The archive contains the fixture and raw JSON and stderr. This is not a
macOS timing measurement. No Starlark change was made: scanner exit status
and prior state validation alone do not establish freshness for this case.

### Rejected repeated scan-path normalization removal

The [paired archive](apple-combined-scan-path-pairs.tar.gz) compares
optimized `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` with a Starlark-only
candidate that normalized scanner paths once per record and kept the
same host observations. Review found a drive-prefixed workspace edge
case; the archived patch and 27 passing focused tests include the fix.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo main | 5.368 / 5.554 s | 4.471 / 4.638 s |
| Scan-path candidate | 5.364 / 5.546 s | 4.464 / 4.592 s |
| Native SwiftPM | 0.620 / 0.645 s | 0.293 / 0.299 s |

All 120 timed runs produced the expected output. Both median improvements
were under 0.2%, so the candidate was not retained.

### Rejected absolute-path normalization shortcut

This [paired archive](apple-normalization-pairs-3944091b.tar.gz) builds
the same optimized shared baseline with argument remapping in both arms.
Only the candidate returns already-normalized absolute paths without
splitting and joining. The archive includes the patch, binary checksums,
three seeds, all 120 timed runs, checked outputs, and validation logs.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo with argument remapping | 2.353 / 2.435 s | 1.401 / 1.455 s |
| Normalization candidate | 2.370 / 2.445 s | 1.418 / 1.460 s |
| Native SwiftPM | 0.631 / 0.684 s | 0.293 / 0.317 s |

All 26 focused prelude tests and all three explicit-module Shellspec
examples passed. Both candidate medians regressed, by 0.7% on edits and
1.2% on no-ops. The shortcut was not retained.

### SDK metadata walk diagnostic

In a [standalone probe](apple-sdk-stat-probe.tar.gz), the macOS SDK had
49,700 entries and accounted for most of the metadata walk. Across 12
alternating pairs, directory-relative stat calls reduced the median from
1,027 to 992 ms (exploratory p95: 1,232 to 1,060 ms). The two arms read the
same entry counts and produced the same metadata checksum. This did not
measure a build or a production fingerprint change. A directory-relative
call can still read an old directory after its pathname has been replaced;
the probe does not cover invalidation under concurrent replacement.

## Exploratory macOS run, 2026-11-29

This run tested an **unshippable** intermediate candidate that skipped all
direct path probes. Adversarial review found that those probes also keep
files and missing toolchain roots in the build receipt. The reviewed patch
preserves both kinds of observations while eliminating redundant alias
resolution. Do not use these timings for the reviewed patch.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo baseline | 2.988 / 3.138 s | 2.023 / 2.097 s |
| Intermediate candidate | 2.723 / 2.828 s | 1.739 / 1.788 s |
| Native SwiftPM | 0.643 / 0.667 s | 0.290 / 0.302 s |

The [exploratory archive](exploratory-explicit.tar.gz) contains all 120
timings, three seeds, toolchain and executable identities, per-run logs,
and checked outputs. A separate [failed smoke run](header-smoke.tar.gz)
edited a C header instead of a Swift body. Struo produced the new result;
the SwiftPM command returned success but its executable printed `15`
instead of `17`. That failed SwiftPM case was not used for performance
comparisons.

## Swift Android release run, 2026-11-29

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo | 0.309 / 0.345 s | 0.186 / 0.203 s |
| Native SwiftPM | 0.282 / 0.310 s | 0.163 / 0.173 s |

The Apple-only patch does not change Swift Android. In this release run,
Struo is about 9% slower on edits and 14% slower on no-ops. The [paired
archive](android-release-paired.tar.gz) keeps all 80 timings, both seeds and
the disassembly and linkage checks. A separate [unspaced smoke
run](android-same-second-smoke.tar.gz) stopped when a successful SwiftPM
build retained return value 18 after the source changed to 19. In the paired
run, each checkout's edits were at least 1.05 seconds apart, outside the
timer. This is not a claim about native SwiftPM's invalidation in general.

### Swift Android main remeasure, 2026-11-29

The same harness remeasured release Struo at
`04f309f4836a599325cc924bf2b306d97687a413` against the pinned native arm.
The [archive](android-main-04f309f4.tar.gz) contains all 80 timings, the
two seeds, the artifact checks, and a separate warm no-op process trace.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo main | 0.392 / 0.479 s | 0.227 / 0.278 s |
| Native SwiftPM | 0.355 / 0.405 s | 0.215 / 0.249 s |

Edit and no-op medians are about 10% and 5% slower, respectively, in this
run. The traced cache hit still launches `swiftc --version`, `swift sdk list`,
and `swift sdk configure --show-configuration`; each SDK command launches
two host compiler target-info probes. The trace is diagnostic only and
does not contribute any samples. Caching only the Swift launchers would
not detect changes to installed SDK bundles or their configuration.

The [shared-baseline archive](android-shared-3944091b.tar.gz) pairs the
same older release binary with an optimized build of
`3944091b345d977f61d31f628f0a245d58c8977b` and native SwiftPM on the same
host. Each cell uses 20 checked runs.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo `04f309f4` | 0.328 / 0.347 s | 0.196 / 0.207 s |
| Struo `3944091b` | 0.317 / 0.339 s | 0.196 / 0.202 s |
| Native SwiftPM | 0.301 / 0.318 s | 0.168 / 0.189 s |

The shared baseline improved the edit median in this pair, but it made
no material difference to the no-op median. Both remain slower than
native, which does not package a separate C++ runtime library.

An [explicit configuration control](android-configured-3944091b.tar.gz)
sets the existing `swift_sdk`, `sdk`, and `resource_dir` target attributes
from `swift sdk configure --show-configuration` in a scratch fixture. This
exercises the default compiler and packaging action without automatic SDK
discovery; it does not change the default target or Struo binary. The exact
scratch manifest and all 80 checked samples are in the archive.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo with a configured SDK | 0.175 / 0.211 s | 0.051 / 0.057 s |
| Native SwiftPM | 0.294 / 0.334 s | 0.174 / 0.202 s |

This configured case beats native in both phases. It is not a speedup to
automatic discovery, which still needs to detect SDK and configuration
changes, and is not a direct timing pair with the default Struo case above.

An [Android probe microbenchmark](android-probe-overlap.json.gz) ran the
same three Swift 6.3.2 commands in alternating order across 20 rounds.
Running `swiftc --version` concurrently with the still-sequential SDK
list and configure commands reduced median wall time from 156 to 131 ms
and exploratory p95 from 168 to 141 ms. Each command returned identical
output in both arms. This measures subprocesses only, not a Struo build.
No concurrency change shipped: overlapping analysis commands needs shared
resource admission and must preserve their observed inputs and error behavior.

A [launcher-only probe](android-sdk-launcher-samples.jsonl) compared
`swift sdk` with direct `swift-sdk` on Linux x86_64, using Swift 6.3.2
and Android NDK r27d. Each arm timed `list`, selected the first line
containing `android`, then timed `configure <that-sdk>
aarch64-unknown-linux-android28 --show-configuration` in the same interval.
After two discarded warm-up pairs, 20 pairs alternated which arm ran first.
Both commands exited successfully with identical stdout and stderr in both
arms in every pair. The normal launcher took 195.0 ms median / 203.4 ms
exploratory p95; direct invocation took 188.1 / 195.5 ms. This is not a
Struo build benchmark. Direct invocation was rejected: the 7 ms saving on
this installation does not justify bypassing the selected `swift` driver's
SDK dispatch, which can differ for wrappers or other toolchain layouts.

### Immutable prelude reuse remeasure on Android

The [Android paired archive](android-prelude-reuse-pairs.tar.gz) compares
optimized Struo `568ba9ab00f44850843102764e04e85c63143a0e` with
`5452b869e25d2c044d6decf466908031d3797c8e`, which includes shared prelude
reuse. The only executable source change between the commits is that reuse.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo before prelude reuse | 367 / 400 ms | 236 / 270 ms |
| Struo with prelude reuse | 364 / 417 ms | 225 / 276 ms |
| Native SwiftPM | 339 / 362 ms | 200 / 265 ms |

The edit median was effectively flat and no-ops improved by 4.6%; the
exploratory p95 rose in both Struo cases. Default SDK discovery remains
slower than the native comparator. All 120 timed builds passed disassembly
and linkage checks.

### Combined resolver baseline on Android

The [paired archive](android-combined-resolver-pairs.tar.gz) compares
optimized Struo `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` with native
SwiftPM. All 80 timed builds passed the disassembly and linkage checks.

| Arm | Warm edit median / p95 | No-op median / p95 |
| --- | ---: | ---: |
| Struo main | 350 / 360 ms | 241 / 251 ms |
| Native SwiftPM | 267 / 274 ms | 154 / 165 ms |

Default Struo was 31% slower on edits and 56% slower on no-ops on this
host. This is a current-baseline comparison, not an A/B test of the resolver.

## Swift Android debug diagnostic

The [debug archive](android-debug-baseline.tar.gz) retains 20 warm edits,
20 no-ops, one seed, and the session logs. On this diagnostic build, warm
edits took 0.494 s median / 0.521 s p95 and no-ops took 0.317 s median /
0.331 s p95. It predates the tightened disassembly check and has no
paired native control; it is not evidence of Android performance parity.

## Rejected explicit-module dependency-key reuse, 2026-11-29

On the same eight-vCPU arm64 Tuist sandbox (macOS 26.6.2, Xcode 26.6
17F113, Apple Swift 6.3.3), compare Struo
`a6e7b95c4b7763d7478ba894cc18363fedf574b8` with that revision plus the
archived patch. Both binaries used
`MISE_DISABLE_TOOLS=pipx:pytest CARGO_PROFILE_RELEASE_DEBUG=0 mise exec -- cargo build --locked --release -j 4 -p struo-cli`.
Use the macOS reproduction command above with the result directory under
`$HOME` and both binaries as arguments. The [archive](apple-module-keys-a6e7b95c.tar.gz)
retains the patch, fixture and binary hashes, three seed runs, 120 timed
runs, action logs, spec results, and checked executable values.

| Arm (20 runs per cell) | Warm edit median / exploratory p95 | No-op median / exploratory p95 |
| --- | ---: | ---: |
| Struo baseline | 5.208 / 5.314 s | 4.331 / 4.547 s |
| Decode dependency keys once | 5.135 / 5.372 s | 4.349 / 4.580 s |
| Native SwiftPM | 0.609 / 0.640 s | 0.287 / 0.302 s |

The median paired relative change was −0.87% for edits and +0.03% for
no-ops. The median interval from Main's scan completion to its first
explicit-module action completion was 56.95 → 56.68 ms on edits and
103.99 → 108.07 ms on no-ops. This interval includes scheduling and cache
work, not just Starlark planning. All timed outputs checked out; both
exploratory p95s worsened, so the candidate was not retained. The first
baseline edit took 10.983 s and remains in the samples.

The 20 baseline no-op session logs show median intervals of 2.601 s from
session start to target analysis, 1.271 s from analysis entry to the first
cached action completion, and 0.425 s from that completion to session
finish. Segment medians need not add up to the wall-time median. The
fixture's SwiftPM workspace declaration is resolved before analysis even
when building `Main`, not the `native` alias. Its resolver runs the confined
`swift -e` location and registry-configuration observations. An additional
configuration capture is conditional on legacy or fingerprint files. The
earlier resolver profile above directly observed two confined waits; these
session logs do not count the confined launches. None of the 20 baseline
no-ops logged a declared local command, so that absence does not rule out
the pre-analysis probes. The SwiftPM adapter owns the shared observation
path; this compiler trial does not change it.

The 26 focused planner tests passed. On Xcode, two of three explicit Apple
Shellspec examples passed. The third failed on both binaries before planning
the native target: SwiftPM configuration capture rejected the `/var` alias
in the spec environment. The timed builds used independent checkouts under
`$HOME` and did not hit this error.

## Direct Apple build after SwiftPM probe batching, 2026-11-29

The [paired archive](apple-probe-batching-88a95a9b.tar.gz) compares the
landed `88a95a9b3a8548e9bc0a8920c3dfeef2c48aa1bc` with its exact parent,
`4b39ec209aa7929473b7867dd644da893a50734d`, and native SwiftPM. Both Struo
arms used the release build command above on the same eight-vCPU arm64
Tuist sandbox (macOS 26.6.2, Xcode 26.6, Apple Swift 6.3.3). Use the macOS
reproduction command above with `TMPDIR` and the result directory under
`$HOME`. The archive contains binary and fixture hashes, the three seeds,
all samples, session logs, and executable validation output.

| Arm (20 runs per cell) | Warm edit median / exploratory p95 | No-op median / exploratory p95 |
| --- | ---: | ---: |
| Struo before batching | 5.215 / 5.715 s | 4.317 / 4.552 s |
| Struo after batching | 4.164 / 4.448 s | 3.298 / 3.523 s |
| Native SwiftPM | 0.637 / 0.692 s | 0.295 / 0.327 s |

Batching was faster in all 40 Struo pairs. The median within-round savings
were 1.048 s for edits and 0.998 s for no-ops. All 120 timed builds produced
the expected executable output; no Struo no-op launched a declared local
command. First-edit outliers (10.920 s before batching and 1.935 s native)
remain in the raw samples.

On no-ops, the median interval before target analysis fell from 2.666 to
1.623 s. Analysis entry to the first cached action completion went from
1.207 to 1.261 s, and the rest of the session from 0.407 to 0.423 s.
These are inclusive intervals, not isolated probe or SDK fingerprint
timings. Batching did not bring the fixture close to native parity.

### Post-batching target-analysis profile

The [profile archive](apple-target-analysis-d9fadb99.tar.gz) contains
three sampled cache hits on optimized `d9fadb99fd04a68c234c87d8a3975cc7a93839f6`,
Xcode 26.6 and the unchanged fixture. Seed with the macOS command above
using only the Struo arm and one round. Run `struo build Main --format json`
again in that arm's seeded working directory with its isolated environment,
`STRUO_LOG=trace`, and `/usr/bin/sample PID 4 1` attached to Struo. These
instrumented runs are separate from the paired wall-time population.

Before target analysis the three traced runs took 1.667, 1.700 and 1.641 s.
Confined host-command waits accounted for 669, 691 and 667 main-thread
samples; regular host commands were also visible. Once analysis began, the
two sibling Swift libraries spent 1.221, 1.038 and 1.230 s in analysis,
overlapping each other. In each run one worker walked a host tree
(645, 627 and 624 samples in the stat fingerprint) while the other waited
for the shared result. These overlapping counts are not additive. The
walk is already shared; duplicating it would not eliminate the critical
path. The sample does not identify the individual tree roots or time the
walk independently. No observation policy was changed.

### Per-root host observation diagnostic

On `e94dabd33d65cc697541d7206dc9bc8b460656d1` plus temporary timers, three
warm cache hits on Xcode 26.6 checked the executable output (`17`). The
[trace archive](apple-sdk-roots-e94dabd3.tar.gz) includes these hits, their
seed and smoke metadata, and a separate failed attempt where the output
checker lost its mise configuration under the isolated home. The failure
is excluded from the ranges below. This is not a paired speed comparison.

| Observation | Range across the three checked hits |
| --- | ---: |
| Confined Swift command before target analysis | 1,113–1,170 ms |
| macOS 26.5 SDK tree | 831–859 ms |
| Swift toolchain `usr/lib` tree | 77–107 ms |
| Three other platform trees, combined | 8.0–8.3 ms |

The tree timers cover the call that computes or reuses each root's digest,
not the sibling targets' wait time. Each root was collected once per run.
The confined command is separate from the SDK walk; the profile does not
attribute all pre-analysis time to it. No observed paths or keys changed.

### Rejected SDK path allocation trial

On `27fc5acc62075e624a6c910accce0e7c4a95fc33`, the candidate borrowed the
relative UTF-8 path rather than copying it during the Unix SDK metadata
walk. The [evidence archive](apple-sdk-path-borrow-27fc5acc.tar.gz) includes
the candidate patch, probe sources, machine and binary identities, and raw
samples, logs and checked outputs from both full build runs. No production
change was retained.

Build each arm with `MISE_DISABLE_TOOLS=pipx:pytest
CARGO_PROFILE_RELEASE_DEBUG=0 mise exec -- cargo build --locked --release
-j 4 -p struo-cli`. Verify the binary hashes differ before running the
macOS command above with 20 rounds and `--native`. The fixture and Xcode
26.6 / Swift 6.3.3 are unchanged from the batching experiment. A first run
reused the old release binary after sync, so it is retained separately as
an identical-binary control. Touching the synced source made Cargo rebuild
the candidate; the corrected run checked the two executable hashes before
timing. All 120 timed builds and three seeds passed output checks in each run.

| Arm (20 runs per cell) | Warm edit median / exploratory p95 | No-op median / exploratory p95 |
| --- | ---: | ---: |
| Struo baseline | 4.003 / 4.227 s | 3.146 / 3.363 s |
| Struo candidate | 3.979 / 4.212 s | 3.157 / 3.295 s |
| Native SwiftPM | 0.593 / 0.629 s | 0.279 / 0.284 s |

The candidate won 11 of 20 pairs in each scenario. Median paired savings
were 31 ms on edits and 15 ms on no-ops; the slowest candidate pairs lost
249 ms and 291 ms, respectively. The identical-binary control showed
median paired differences of 1 ms on edits and −32 ms on no-ops, so the
candidate run does not show a convincing build improvement.

An isolated warm-metadata probe over the macOS 26.5 SDK saved 7 ms at the
median pair (14/20 wins). Median / exploratory p95 was 317 / 512 ms
before and 314 / 512 ms after; the slowest candidate walk was 665 ms.
All 40 SDK fingerprints matched. Mixed-tree fingerprints also matched on
macOS and Linux before and after a same-size replacement with its old mtime
restored. Linux returned identical invalid UTF-8 errors; the macOS
filesystem refused to create the invalid name. No observations were removed.

## Native implementation references

- [Swift driver 6.3.2](https://github.com/swiftlang/swift-driver/blob/7d6b844f0c2497a997770a11536598b187066be9/Sources/SwiftDriver/IncrementalCompilation/IncrementalDependencyAndInputSetup.swift#L21-L62)
  derives incremental planning state using the output file map and prior
  build record. Driver state is a separate optimization from Struo's
  external action cache.
- [SwiftPM 6.3.2](https://github.com/swiftlang/swift-package-manager/blob/a078edb5002355fb42b594cfda67f7d55053ad79/Sources/Build/BuildOperation.swift#L284-L318)
  reuses a previously generated build description when the package structure
  and traits match. This is the open-source native build backend, not a
  source match for the Apple Swift 6.3.3 binary measured here.
- [rules_swift](https://github.com/bazelbuild/rules_swift/blob/d27e50307ac9f818298f5c845f0cd058e48c1c5f/swift/internal/compiling.bzl#L150-L192)
  creates the explicit map from transitive module providers and declares
  the matching compiler inputs. Its graph model supplies that information
  before compilation; avoiding Struo's native-graph scan would require an
  equally complete input model, not dropping validation.
