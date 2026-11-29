# Xcode adapter orchestration

The benchmark runs on macOS and uses the repository's two-target native app and extension fixture. It checks the Struo graph fingerprint without the source-byte component, runs the app after each build to check the exact semantic edit, and checks that the extension is still embedded. The native control uses `xcodebuild -showBuildSettings` for discovery and `xcodebuild build` for the build cases. The two discovery commands have different outputs, so they measure practical discovery latency, not equivalent computational work.

The script removes the fixture's scripted phases from all modes to isolate native build orchestration. When a native control is requested, it also supplies the same product references, embed phase and generated Info.plist setting in every mode. Each mode has an independent live workspace, local cache and output tree. Samples alternate or rotate order. Setup, correctness checks and seeds are outside the measured cases. The change tracker is disabled to expose graph derivation instead of measuring watcher-backed receipt hits. This is not a network-cache comparison.

```sh
python3 benchmarks/xcode-discovery/measure.py --before /path/to/baseline/struo \
  --after /path/to/candidate/struo --native --rounds 21 --output /tmp/xcode-paired
python3 benchmarks/xcode-discovery/measure.py --before /path/to/baseline/struo \
  --after /path/to/candidate/struo --native --rounds 21 --xcconfig-settings 1200 \
  --output /tmp/xcode-paired-xcconfig
```

Use identical Rust build profiles for both Struo binaries. The generated 1,200-setting variant is a scaling control, not a claim about typical project size. The nearest-rank p95 is exploratory and includes all successful measured trials; inspect the maxima too. `--probe` inserts tool wrappers and is for separate discovery observation runs, not wall-clock comparisons.

## Published debug baseline and rejected experiment

The initial runs used a Struo debug build from `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`, Rust 1.99.0, and a Tuist Apple silicon VM with macOS 26.6.2 and Xcode 26.6 (17F113). The unmodified fixture had no xcconfig. [Published baseline](results/published-untraced/summary.json) and [separate host-probe trace](results/published-probes/samples.jsonl) show that the graph asks the native shim to find the SDK and Swift compiler, and launches `xcodebuild -version` once. A standalone control measured three version calls at 40, 30 and 30 ms, and `xcrun --find xcodebuild` at approximately 10, 0 and 0 ms with `/usr/bin/time -p` centisecond precision. The wrapper trace cannot measure or exercise a branch restricted to the unwrapped system binaries.

A rejected candidate used `xcrun --find xcodebuild` and converted the selected Xcode bundle's `version.plist` for the version and build strings, with a legacy fallback. [Its paired trial](results/trial/summary.json) showed 0.518 → 0.489 s median discovery and 1.144 → 1.117 s median warm edits, but the worst warm edit increased from 1.773 to 3.357 s. The graph fingerprints and app behavior agreed. This did not prove preservation of native failure semantics or replay invalidation. The review showed that graph replay can trust command executable identity without rerunning the probes. Bundle metadata also cannot prove that a selected executable launches or answers with those strings. The candidate was withdrawn; `xcodebuild -version` remains unchanged.

## Published release vs. native Xcode

[The initial release comparison](results/main-native/summary.json) uses `cargo build --locked --release -p struo-cli --bin struo` on the same published source revision and 20 paired observations per case. The native fixture compatibility adjustments described above were used in both modes. All builds agreed on observable app behavior and embedded the extension.

| Case | Published Struo median / exploratory p95 | Xcode median / exploratory p95 |
| --- | ---: | ---: |
| Discovery | 0.128 / 0.148 s | 0.515 / 0.693 s |
| No-op build | 0.241 / 0.260 s | 0.675 / 0.901 s |
| Warm semantic edit | 0.543 / 0.567 s | 0.900 / 1.186 s |

These results apply to this two-target fixture. They do not imply native parity on a different workload, a change-tracker hit, a different SDK, or a release build of the app itself (the app is Debug in all modes; Struo is built in release mode).

## In-place xcconfig overlays

The release candidate assigns into the settings dictionary already being built instead of cloning it for every xcconfig assignment. These first trials compare the candidate applied to `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3` with the untouched base. Each case has 21 paired observations; the summaries pin fixture and binary hashes. Struo graph fingerprints matched and every build passed the app and extension checks.

| Fixture | Case | Before median / p95 | After median / p95 | Native median / p95 |
| --- | --- | ---: | ---: | ---: |
| [Plain](results/paired-plain/summary.json) | Discovery | 0.126 / 0.132 s | 0.124 / 0.134 s | 0.510 / 0.538 s |
| Plain | No-op | 0.245 / 0.356 s | 0.238 / 0.284 s | 0.670 / 0.999 s |
| Plain | Warm edit | 0.541 / 0.593 s | 0.528 / 0.561 s | 0.892 / 0.925 s |
| [1,200 settings](results/paired-xcconfig/summary.json) | Discovery | 0.151 / 0.157 s | 0.126 / 0.138 s | 0.522 / 0.563 s |
| 1,200 settings | No-op | 0.270 / 0.286 s | 0.237 / 0.243 s | 0.788 / 1.041 s |
| 1,200 settings | Warm edit | 0.599 / 0.611 s | 0.560 / 0.579 s | 0.910 / 1.163 s |

The plain fixture has no xcconfig, so its small timing swings are a control, not evidence of an xcconfig speedup. Its discovery p95 was slightly slower. The generated-settings fixture gained about 25 ms in discovery, 33 ms in no-op builds, and 40 ms on warm edits at the median.

## Reusing a top-level xcconfig during resolution

The second round uses `04f309f4836a599325cc924bf2b306d97687a413` as its base. The resolver retains one flattened xcconfig only for the duration of its call. An included file is never reused as a top-level result or vice versa. A test probe counted eight reads before and six after across two lookups of one root, a different root in the same include cycle, and a fresh resolver context. The [separate host-tool trace](results/round2-probes/samples.jsonl) still shows the selected Xcode version check and Swift/SDK probes.

Run the shared-config scaling control by adding `--shared-xcconfig` to the 1,200-setting command above. This uses one generated file as the base configuration for the project and both targets. Each reported case has 21 paired observations. The before and after graph fingerprints agree, and all builds validate the app output and embedded extension.

| Fixture | Case | Before median / p95 | After median / p95 | Native median / p95 |
| --- | --- | ---: | ---: | ---: |
| [Shared config](results/round2-shared/summary.json) | Discovery | 0.132 / 0.222 s | 0.128 / 0.144 s | 0.532 / 0.687 s |
| Shared config | No-op | 0.257 / 0.357 s | 0.242 / 0.311 s | 0.819 / 1.003 s |
| Shared config | Warm edit | 0.566 / 0.630 s | 0.542 / 0.710 s | 0.934 / 1.201 s |
| [Plain](results/round2-plain/summary.json) | Discovery | 0.131 / 0.141 s | 0.130 / 0.159 s | 0.542 / 0.662 s |
| Plain | No-op | 0.246 / 0.274 s | 0.243 / 0.255 s | 0.712 / 0.981 s |
| Plain | Warm edit | 0.569 / 0.623 s | 0.551 / 0.572 s | 1.037 / 1.460 s |

Shared-config warm-edit p95 and maximum both increased (maximum 0.978 → 1.147 s), while the median decreased. The plain control's discovery p95 also increased. The distributions include ship-ready correctness checks, but the small timing changes should not be interpreted as general estimates of the cache speedup.

### Rerun on the published Helix baseline

The November 29 rerun compared `3944091b345d977f61d31f628f0a245d58c8977b` with the same tree plus the xcconfig reuse patch (local candidate `1fde027e08b13eba53749cd14f30b98758c4bef0`). Both CLI binaries used `mise exec rust -- cargo build --locked --release -p struo-cli --bin struo`. The run used the commands above on an Apple M5 Pro VM with eight vCPUs and 8 GiB, Xcode 26.6, Apple Swift 6.3.3 and Rust 1.99.0. The workspace, settings, build output and sequence of semantic edits were identical to the second round. There was no network cache and no change tracker. The summary files pin binary and fixture hashes.

| Fixture | Case | Before median / p95 | After median / p95 | Native median / p95 |
| --- | --- | ---: | ---: | ---: |
| [Shared config](results/helix-shared/summary.json) | Discovery | 0.137 / 0.152 s | 0.132 / 0.170 s | 0.525 / 0.815 s |
| Shared config | No-op | 0.257 / 0.264 s | 0.246 / 0.265 s | 0.897 / 0.966 s |
| Shared config | Warm edit | 0.566 / 0.597 s | 0.548 / 0.591 s | 0.939 / 1.191 s |
| [Plain](results/helix-plain/summary.json) | Discovery | 0.126 / 0.136 s | 0.126 / 0.134 s | 0.511 / 0.520 s |
| Plain | No-op | 0.251 / 0.272 s | 0.241 / 0.252 s | 0.676 / 0.891 s |
| Plain | Warm edit | 0.560 / 0.582 s | 0.545 / 0.573 s | 0.901 / 1.129 s |

Each row has 21 observations per mode; see the [shared](results/helix-shared/samples.jsonl) and [plain](results/helix-plain/samples.jsonl) samples and corresponding command [logs](results/helix-shared/logs.tar.gz) ([plain](results/helix-plain/logs.tar.gz)). Graph fingerprints agreed before and after, and all builds passed the app and extension checks. Six macOS ShellSpec examples passed separately, including the same-size, same-mtime include edit with the change tracker disabled. The shared-config discovery and no-op p95s increased versus the Struo baseline; all measured Struo candidate medians and p95s remained below native. These are successive edits of one leaf source, not independent seed restores, a core edit, or a claim of equivalence between the discovery commands.

## Empty override fast path (not adopted)

The [trial patch](results/round3-candidate.patch.gz) returned already-merged target settings directly when no build-setting overrides were supplied. Review found no correctness blocker, and 129 Xcode prelude tests and six macOS specs passed. The same release build command and 21-round paired protocol as above were used against `e84417df1e048c61c70fbbe1fa73551ab85c71fe`, then against `5452b869e25d2c044d6decf466908031d3797c8e`, which includes immutable built-in prelude reuse. Each summary records exact binary hashes. The four raw sample sets retain graph digest and app output checks, including outliers.

| Fixture and case, after shared prelude reuse | Baseline median / p95 | Candidate median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| [Shared config](results/round3-prelude-after-shared/summary.json), discovery | 131 / 139 ms | 129 / 157 ms | 526 / 743 ms |
| Shared config, no-op | 251 / 266 ms | 242 / 327 ms | 707 / 936 ms |
| Shared config, warm edit | 555 / 628 ms | 545 / 575 ms | 920 / 1,210 ms |
| [Plain](results/round3-prelude-after-plain/summary.json), discovery | 129 / 140 ms | 129 / 134 ms | 513 / 530 ms |
| Plain, no-op | 251 / 277 ms | 242 / 250 ms | 679 / 914 ms |
| Plain, warm edit | 559 / 570 ms | 547 / 573 ms | 904 / 1,138 ms |

The trial did not improve the discovery tail it targeted on the shared fixture. Its build median gains were small, and shared no-op p95 also increased. The [pre-reuse shared](results/round3-prelude-before-shared/summary.json) and [pre-reuse plain](results/round3-prelude-before-plain/summary.json) runs are retained separately. These runs are not an isolated comparison of the prelude change itself. The published baseline was already faster than native in every measured median and exploratory p95, so the trial is not adopted.

## Source references

- [Swift Build describes and caches plans](https://github.com/swiftlang/swift-build/blob/d417bbcdd46bcd5afb99cc810b3d769d3e7f922f/Sources/SWBTaskExecution/BuildDescriptionManager.swift#L372-L445) by a build-description signature, with an in-memory lookup and an on-disk fallback. [Persistent build operations](https://github.com/swiftlang/swift-build/blob/d417bbcdd46bcd5afb99cc810b3d769d3e7f922f/Sources/SWBBuildSystem/BuildOperation.swift#L451-L482) select a persistent build database; [the build system cache](https://github.com/swiftlang/swift-build/blob/d417bbcdd46bcd5afb99cc810b3d769d3e7f922f/Sources/SWBBuildSystem/BuildOperation.swift#L538-L582) also checks environment and description before reusing the engine. This source describes the open-source engine, not the closed `xcodebuild` frontend or undocumented licensing behavior.
- [Swift Build's xcconfig loader](https://github.com/swiftlang/swift-build/blob/d417bbcdd46bcd5afb99cc810b3d769d3e7f922f/Sources/SWBCore/MacroConfigFileLoader.swift#L165-L280) tracks include resolution, reports include cycles and folds included assignments into the includer's table. The Struo change keeps Struo's existing inheritance and include semantics; it only stops copying the accumulated settings map for every assignment.
- [rules_apple](https://github.com/bazelbuild/rules_apple/blob/c064681113880b90802bab632f7aed3ca0079c40/apple/internal/environment_plist.bzl#L55-L86) supplies platform and version through configured Xcode action inputs. [rules_swift](https://github.com/bazelbuild/rules_swift/blob/d27e50307ac9f818298f5c845f0cd058e48c1c5f/swift/toolchains/xcode_swift_toolchain.bzl#L917-L946) likewise wires the selected Xcode provider to environment and execution requirements. These rules are useful references for identity and action boundaries, not evidence that native project discovery can skip a tool check.
- [Buck2's Apple toolchain provider](https://github.com/meta/buck2-prelude/blob/125b8ba1c788bc3fe9e40d386b2afa058a4449ac/apple/apple_toolchain_types.bzl#L12-L51) carries SDK path and Xcode version as distinct values. Its build version is optional for selected-Xcode toolchains; the provider is not a substitute for Struo's native project discovery probe.
