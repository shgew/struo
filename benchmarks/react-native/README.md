# React Native bundle warm loop

Compare two pinned Linux Struo executables on the React Native 0.86 starter at `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`. The fixture uses its checked-in npm lockfile. Each executable gets an independent checkout, home, and local cache. The optional native control invokes the locked React Native CLI, Hermes and the source-map composer directly on Linux x86_64. This measures the Android-platform JavaScript bundle, not an APK, a Gradle no-op, or an Xcode build.

```sh
mise exec -- python3 benchmarks/react-native/paired.py /path/to/before \
  .amp/in/react-native-results --include-native --after /path/to/after
```

Omit `--after` for a baseline-only comparison against native.

Use optimized release builds for comparisons against native. Keep compiler settings identical across Struo executables, and record both source revisions and build settings alongside the generated binary digests. The harness times 20 rounds by default, cycling through all arm orders. It excludes install and seed work from the summary. Each round changes the same property in `App.tsx`, builds again without changes, and compares bytecode, generated assets, and the composed map with checkout prefixes removed. It retains the seed and first edit outputs for inspection. Child processes get isolated homes, temp directories and cache configuration; the OS page cache is shared. Struo uses a 4 GiB memory limit, four Metro workers, local caches and a disabled change tracker. Native Metro uses the same worker count and retains its default transform cache, but starts with fresh output paths on every run. Its direct CLI control is minified to match Struo and still reruns on a no-op; Gradle's Hermes task disables Metro minification and can skip an up-to-date task. Results include every round, including losses; p95 is exploratory and is reported only with at least 20 observations per cell.

## Source references

- The pinned React Native Gradle plugin's `BundleHermesCTask.kt` runs Metro with `--reset-cache`, compiles to a distinct temporary Hermes output, then moves the compiler map and composes it with the Metro map. The direct CLI comparison keeps Metro's usual warm transform cache instead of passing the Gradle task's reset flag.
- The locked Metro `Transformer.js` keys transforms by the Metro/transformer cache version, project-relative path, transform options, and source SHA-1. Its standard `FileStore` does not enforce a byte quota. A future reuse design must also account for arbitrary config/plugin inputs, local-state ownership, and bounds before dropping the reset.
- [Buck2's pinned JS prelude](https://github.com/facebook/buck2/tree/0f967e6b3c0086d8fcfc9a7da2589bc4380d2428/prelude/js) separates batched file transforms from bundle assembly through declared artifacts and a declared worker protocol. [Aspect's pinned Bazel JS rule](https://github.com/aspect-build/rules_js/blob/2713f96595286b39388398c3addbda3260b804e4/js/private/js_run_binary.bzl) gathers declared transitive source and npm inputs, prepares the execution tree, and declares the command's outputs. Neither design justifies sharing a writable dependency tree or guessing a custom Metro transformer's invalidation rules.

## Optimized baseline, 2026-11-29

Public Struo source at `3944091b345d977f61d31f628f0a245d58c8977b`, built with rustc 1.99.0 using `mise exec -- env CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo build --release --locked -p struo-cli -j 4`. Binary SHA-256: `9ab16db869764fda98d946e8a2c62ccedcb5e229521ae609180386f91af65293`. The optimized local build is not a distributed release artifact. Two-arm run on a 16-CPU, 8 GiB Linux x86-64 orb using Node 26.10.0.

| Scenario | Struo median / exploratory p95 | Native CLI median / exploratory p95 | Paired Struo losses |
| --- | ---: | ---: | ---: |
| Warm no-op | 1.648 / 1.793 s | 2.451 / 2.640 s | 0 / 20 |
| Warm semantic edit | 7.770 / 8.292 s | 2.519 / 2.951 s | 20 / 20 |

All 80 timed builds matched bytecode, assets, and the normalized source map across arms in each round. Metro's command phase had a 4.370 s median in Struo versus 0.814 s in the native arm. Hermes was 1.533 / 1.455 s; composing maps was 0.257 / 0.247 s. The phase comparison does not isolate the effect of clearing caches from the effect of staging and configuration differences. No Gradle or Xcode performance inference follows. See the [paired samples](results/published-baseline/pairs.json) and [raw evidence](results/published-baseline/raw.tar.gz).

## Metro reset probe and rejected candidate

`reset_probe.py` runs the locked Metro runner directly against a disposable, seeded Struo staging tree. It alternates reset and retained temporary directories on the same edit and requires matching bundle, map, and asset hashes. The first retained run was cold (4.706 s); the four subsequent retained runs had a 1.032 s median versus 4.625 s for those same reset rounds. This probe retains both Metro caches and excludes Struo orchestration. It cannot establish that a transform-only cache will yield the same gain. See the [probe samples](results/reset-probe/samples.json) and [process logs](results/reset-probe/raw.tar.gz).

The managed transform-only experiment based on `e84417df1e048c61c70fbbe1fa73551ab85c71fe` never reached a timed pair. Metro returned success on the seed, but the workspace-state validator rejected the staged project: the recorded dependency copy predates the source overlays. A pre-execution snapshot of the fully assembled tree or a single owning staging action would be needed to validate it without weakening checks. Independent review also found invalidation gaps for transforms that read sibling files, and capacity and corruption paths that can turn a cache miss into a build failure. The experiment is not shipped. `--after-managed-metro` reproduces the manifest adjustment when replaying the [archived candidate patch](results/managed-metro-rejected/raw.tar.gz).

Passing `-source-map` to the locked Hermes compiler did not replace React Native's map composer either. Its output bytecode matched, but the emitted map contained one packager source and no `sourcesContent`, versus 535 sources and their contents in the composed map. Keep the separate composition step.

## Release retest after shared prelude reuse

Both Struo arms use the same optimized build settings above and source at `5452b869e25d2c044d6decf466908031d3797c8e`, which includes the shared immutable-prelude speedup. The candidate adds only the asset ownership patch recorded in the [raw run](results/release-asset-ownership/raw.tar.gz). All 120 timed builds matched bytecode, assets and the normalized source map. The historical baseline and this run used different sessions; changes between runs cannot be attributed to the shared prelude speedup alone.

| Scenario | Clean main median / exploratory p95 | Asset fix median / exploratory p95 | Native CLI median / exploratory p95 | Fix losses vs main / native |
| --- | ---: | ---: | ---: | ---: |
| Warm no-op | 1.598 / 1.759 s | 1.597 / 1.916 s | 2.207 / 2.820 s | 12 / 20; 0 / 20 |
| Warm semantic edit | 7.409 / 9.049 s | 7.383 / 10.309 s | 2.358 / 3.728 s | 11 / 20; 20 / 20 |

This is a cache-hit correctness fix, not a wall-time speedup: it removed 40 standalone asset preparation actions across 20 no-ops and preserved the existing asset inode, but medians were effectively flat and both exploratory p95s were higher. The regression failed on clean optimized main and passed on the candidate, which also passed all five React Native CLI tests. See the [paired samples](results/release-asset-ownership/pairs.json), [binary digests](results/release-asset-ownership/metadata.json) and [raw run](results/release-asset-ownership/raw.tar.gz).
