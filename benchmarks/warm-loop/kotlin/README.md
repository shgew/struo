# Kotlin warm build loops

These runs compare local warm builds on optimized Struo and Gradle. Each cell
retains 20 no-op/edit pairs. The p95 is exploratory nearest-rank. Seeds and
warm-up are kept separately from the measured pairs.

## Java-only archive

The fixture builds a synthetic single-source Java 17 library with
`kotlin_jvm_library` and Gradle's `java-library` plugin. Both use the same local
Kotlin stdlib JAR, Temurin 17.0.21.1+2, and the Gradle 8.13 wrapper pinned by
Mockito-Kotlin `29a7a996b29c83cfd4c08b5f2f85c88728640da2`. This is not a
benchmark of Kotlin source compilation. Each tool gets its own workspace and
cache. The harness rotates the tool order, performs the same semantic edit,
checks the cache or task status, and runs each JAR to validate the edited value.

The broad trial on Struo `3944091b345d977f61d31f628f0a245d58c8977b` lost
14 default-toolchain edit pairs and 6 default no-op pairs. The shared baseline
already caches default version probes. The accepted change skips the unused
Kotlin probe only for an explicit compiler override and preserves the observed
Java runtime, javac and stdlib identities. Kotlin-bearing and default-toolchain
targets keep the baseline path.

| Configuration | Workflow | No-op median / p95 (s) | Edit median / p95 (s) |
| --- | --- | ---: | ---: |
| Explicit `kotlinc` | Struo baseline | 1.165 / 1.231 | 1.430 / 1.581 |
| Explicit `kotlinc` | Struo candidate | 0.106 / 0.126 | 0.390 / 0.434 |
| Explicit `kotlinc` | Gradle | 0.415 / 0.459 | 0.438 / 0.496 |
| Default | Struo baseline | 0.032 / 0.035 | 0.349 / 0.376 |
| Default | Struo candidate | 0.031 / 0.036 | 0.336 / 0.379 |
| Default | Gradle | 0.454 / 0.513 | 0.487 / 0.530 |

The candidate won all 40 explicit-override pairs against the Struo baseline.
It lost two edit pairs to Gradle. In the default control, the candidate lost
nine no-ops and nine edits against the Struo baseline. The median paired ratios
were 0.977× and 0.991×, respectively, consistent with no material change in
that configuration. All 252 invocations, including seeds and warm-up, passed
the JAR execution check.

The new ShellSpec regression fails on the baseline: its Java-only archive
tries to run a nonexistent configured Kotlin compiler. It passes on the
candidate and checks that changing the runtime build string at the same JDK
path turns a cache hit into a miss. All 11 Kotlin JVM and shim specs passed on
the optimized candidate.

## Native framework baseline

The Native test compares a one-source iOS arm64 simulator framework with its
Gradle Kotlin Multiplatform counterpart. The benchmark used Xcode 26.6,
Kotlin/Native 2.4.0, Gradle 8.13, Temurin 17.0.21.1+2, and optimized Struo at
`3944091b345d977f61d31f628f0a245d58c8977b` in a Tuist macOS sandbox. The
commands differ in compiler phases and flags, so this is a workflow comparison.
Each edit checks additions and removals in the generated Objective-C header,
plus the module map, plist, and arm64 binary. It does not run the framework in
a simulator host application.

| Workflow | No-op median / p95 (s) | Edit median / p95 (s) |
| --- | ---: | ---: |
| Struo | 0.226 / 0.259 | 5.598 / 6.263 |
| Gradle | 0.440 / 0.505 | 0.814 / 0.955 |

Struo won all 20 no-ops and lost all 20 edits. The earlier auto-cache diagnostic
reported 77.90 s on the cold cache and 1.68 and 1.69 s on the warm cache. It used
a shared mutable compiler cache, so those numbers do not establish that the
flags are safe for reuse. No Native execution change is included.

## Reproduce and inspect

Extract `evidence.tar.gz` for the exact Python runners, source patches, metadata,
validation output, all individual timings and logs. Build the before and after
Struo binaries with `CARGO_BUILD_JOBS=4 mise exec -- cargo build --release -p
struo-cli --bin struo` from the pinned revision and patch. Use the pinned
Mockito-Kotlin checkout for the wrapper. Run with separate caches on an idle
machine. Gradle downloads its dependencies before the measured offline builds.

```sh
KOTLIN_PAIR_STRUO_BASE=3944091b345d977f61d31f628f0a245d58c8977b KOTLIN_PAIR_CUSTOM=1 \
  mise exec -- env -u JAVACMD python3 java-only-3944091b-narrow-1/run.py \
    /path/to/before/struo /path/to/after/struo /path/to/wrapper /path/to/new-results
```

Use `KOTLIN_PAIR_CUSTOM=0` for the default-toolchain control. The Native runner
documents its arguments in `--help`; run it on macOS with a separate new results
directory and the same pinned Native compiler, Gradle wrapper and Xcode.
