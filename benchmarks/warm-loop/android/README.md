# Android SDK warm-loop comparison

This measures two Struo revisions and optionally native Gradle on the pinned
Android binary starter. Its app uses a resource label, a Kotlin activity, and
a Java library. It builds an unsigned APK; it does not run an emulator.

Each mode gets an independent checkout and persistent local cache. Gradle
uses a warmed Gradle user home, daemon, offline dependency resolution during
trials, and the local Gradle build cache. Struo carries its own local action
cache and has the change tracker disabled. There is no network shaping and
the untimed seed isn't a cold-build comparison.

The timer covers the CLI invocation only. Run order alternates for two modes
and rotates in both directions with Gradle. The four measured blocks run in
this order:

1. No-op with all outputs present.
2. Warm restoration after removing only the final APK outside the timer.
3. Resource edit changing the app label each round.
4. Java edit changing a string literal in the library each round.

The harness checks identical edited source bytes across modes, checks the
APK's label with AAPT2, and checks for the changed Java string and Kotlin
activity descriptor in DEX. The two Struo builds must also agree on DEX
bytes. Gradle uses a different resource and DEX pipeline and need not emit
identical bytes; it owns the shared resources in the app rather than in a
separate resource target. These checks validate packaging, not behavior on a
device. p95 is exploratory nearest rank. Keep the maximum and every measured
sample, including slower results.

## Reproduce

Use Java and Kotlin from `mise`, a Linux install of SDK platform 35 and
build-tools 35.0.0, two Struo binaries built with the same profile, and
optionally Gradle 8.14.3. The native fixture selects AGP 8.12.3 and Kotlin
2.4.21. Pass fresh work and results directories; keep the machine otherwise
idle during the run.

```sh
mise exec -- python3 benchmarks/warm-loop/android/run.py \
  --before /path/to/base/struo --before-revision "$BASE" \
  --after /path/to/candidate/struo --after-revision "$CANDIDATE" \
  --fixture-revision "$FIXTURE" --sdk /path/to/android-sdk \
  --gradle /path/to/gradle-8.14.3/bin/gradle --gradle-home /path/to/gradle-home \
  --work /path/to/new-work --results /path/to/new-results --pairs 20
```

## Native and build-system references

- [Gradle 8.14.3 `ExecuteActionsTaskExecuter`](https://github.com/gradle/gradle/blob/v8.14.3/subprojects/core/src/main/java/org/gradle/api/internal/tasks/execution/ExecuteActionsTaskExecuter.java)
  sends task work to the execution engine, with an explicit forced-full-run
  reason when needed. [`SkipUpToDateStep`](https://github.com/gradle/gradle/blob/v8.14.3/platforms/core-execution/execution/src/main/java/org/gradle/internal/execution/steps/SkipUpToDateStep.java)
  skips work only when change tracking finds no rebuild reason, reusing the
  prior execution's recorded outputs.
- [AGP `DexArchiveBuilderTask`](https://android.googlesource.com/platform/tools/base/+/b42612960a569604e7badc9c5ba7575d50121ee8/build-system/gradle-core/src/main/java/com/android/build/gradle/internal/tasks/DexArchiveBuilderTask.kt)
  declares incremental classpath inputs by scope. It converts changed classes
  or JARs before a later merge and gates incremental execution on matching
  bucket configuration. This is an upstream source reference, not the source
  revision of the benchmark's AGP 8.12.3 release.
- [Buck2 Android binary rules](https://github.com/facebook/buck2/blob/0f967e6b3c0086d8fcfc9a7da2589bc4380d2428/prelude/android/android_binary.bzl)
  pre-dex suitable packaging dependencies before merge and retain a whole
  program path when pre-dexing is incompatible with processing options.
- [Bazel rules_android](https://github.com/bazelbuild/rules_android/blob/5a9ce609145d73cf058c651e2b67b1492636a4f1/rules/android_binary/impl.bzl)
  resolve AAPT2 through a toolchain, then pass the processed resource provider
  into Android Java compilation. Resource and code work have separate inputs.

Neither native split DEX approach justifies caching every JAR solely by its
own bytes: desugaring, classpath, merge and option changes need explicit
invalidation. This comparison does not change DEX granularity.

## Output setup round, 2026-11-29

20 observations per cell on a 16-CPU, 8 GiB Linux orb. These are dev-profile
Struo binaries (`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false`),
not release builds. Values are median / exploratory p95, in seconds.

| Scenario | Struo before | Struo after | Gradle |
| --- | ---: | ---: | ---: |
| No-op | 1.718 / 2.021 | 1.568 / 1.920 | 0.665 / 0.967 |
| Restore missing APK | 1.416 / 1.467 | 1.366 / 1.467 | 0.515 / 0.565 |
| Resource label edit | 8.657 / 9.285 | 8.681 / 9.486 | 0.565 / 0.615 |
| Java literal edit | 7.630 / 8.083 | 7.680 / 8.233 | 0.565 / 0.615 |

No-op and restore medians fell by 8.8% and 3.6%. Both edit medians and tails
were slightly slower; this run does not establish the cause of the small
differences. Gradle won every scenario. Its daemon and incremental compiler
and dexing behavior were left enabled. Gradle's packaged D8 is not the SDK
D8 used by Struo and emitted warnings about rewriting Kotlin metadata during
the preliminary build; both APKs passed the stated packaging checks. The
timings include process exit detection from Python's timed subprocess wait.

All 240 trials and three seeds succeeded. The 405 raw files were compared
byte-for-byte to the archived files. [Metadata](results/setup/meta.json),
[samples](results/setup/samples.jsonl), [summary](results/setup/summary.json),
[raw logs](results/setup/raw.tar.gz), and the [candidate patch](results/setup/candidate.patch.gz)
pin the exact measured source and executable bytes. The code was later rebased
without Android changes. Google SDK platform 35 r02 and build-tools 35.0.0
archives were checked against repository SHA-1 values
`0bb560a90a7a2cbd0dd8348224d518b638fe7949` and
`2cfaa0bbb2336e9ec18ed3ecea84fa2e2af607bc`; the Gradle archive's SHA-256 is
`bd71102213493060956ec229d946beee57158dbd89d0e62b91bca0fa2c5f3531`.

The first review found that cold remote executors such as E2B reject inline
filesystem setup. The candidate retains staged directory setup for remote
execution; a second review found no blocker after tracing that path and the
local restore path. The remote declaration regression failed before the
fallback and passed after it. No live E2B worker was run.

The [initial process trace](results/setup/current-noop.execve.gz) shows version
probes and repeated JVM startup. On a resource edit, Gradle's Kotlin compile
and DEX tasks stayed up-to-date. Struo ran both; in the candidate resource
edit traces, D8 and Kotlin are the largest commands. The [adapter fingerprint
control](results/setup/edit-adapter-fingerprints.json) isolates one further
cause: only the aggregate prior-action dependency changed for an unchanged
Java adapter. Narrowing that dependency requires declaring the actual files
read, not just switching off the ordering flag.

## Rejected adapter experiment, 2026-11-29

The candidate removed aggregate prior-action dependencies from the two
generated Java adapter compiles. This is not a shipped optimization: a
PATH-selected `javac` wrapper can read prior outputs not declared by the
adapter. A follow-up launcher check could not prove isolation either, since
even a stock JDK launcher loads libraries outside the launcher file. Only
the unguarded candidate was measured.

20 observations per cell, with the same fixture, tools and profile as the
output setup round. Values are median / exploratory p95, in seconds.

| Scenario | Struo before | Rejected candidate | Gradle |
| --- | ---: | ---: | ---: |
| No-op | 1.266 / 1.316 | 1.266 / 1.316 | 0.465 / 0.514 |
| Restore missing APK | 1.266 / 1.316 | 1.266 / 1.316 | 0.515 / 0.515 |
| Resource label edit | 8.231 / 8.987 | 7.555 / 8.183 | 0.464 / 0.565 |
| Java literal edit | 6.931 / 7.581 | 6.856 / 7.580 | 0.464 / 1.066 |

The resource edit median fell by 8.2%, but warm timings were effectively
unchanged and the candidate's worst Java edit rose from 7.738 to 8.435
seconds. Gradle won all four comparisons. See the exact
[metadata](results/rejected-adapter/meta.json),
[samples](results/rejected-adapter/samples.jsonl),
[summary](results/rejected-adapter/summary.json),
[raw logs](results/rejected-adapter/raw.tar.gz),
[measured patch](results/rejected-adapter/candidate.patch.gz), and
[unmeasured guard patch](results/rejected-adapter/rejected-guard.patch.gz).
