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

## Swift Android debug diagnostic

The [debug archive](android-debug-baseline.tar.gz) retains 20 warm edits,
20 no-ops, one seed, and the session logs. On this diagnostic build, warm
edits took 0.494 s median / 0.521 s p95 and no-ops took 0.317 s median /
0.331 s p95. It predates the tightened disassembly check and has no
paired native control; it is not evidence of Android performance parity.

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
