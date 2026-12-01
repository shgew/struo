# SwiftPM adapter orchestration baseline

The pinned synthetic package in `measure.py` has a Swift library (`Core`)
and an executable product (`Runner`). It has no remote dependencies, plugins,
or resources. This isolates fixed overhead; it is not evidence about larger
packages, remote dependency acquisition, or compiler incrementality across
many files.

## Published source baseline

Source: [`1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`](https://github.com/tuist/struo/commit/1ebb59e1a8509fe82a8d579e8994cb0722eec5d3).
This is a locally built debug binary, not a release.
The 8-vCPU Tuist sandbox ran macOS 26.6.2 on arm64, Xcode 26.6, Swift 6.3.3,
and Rust 1.99.0. OS and binary identity are recorded in `published-baseline/meta.json`.

| Scenario | Struo median / exploratory p95 | SwiftPM median / exploratory p95 |
| --- | ---: | ---: |
| Cold project discovery diagnostic | 1.132 / 1.142 s | 0.129 / 0.134 s |
| Warm no-op | 0.889 / 0.964 s | 0.284 / 0.306 s |
| Warm leaf semantic edit | 1.682 / 1.765 s | 0.448 / 0.486 s |
| Warm core semantic edit | 1.835 / 1.868 s | 0.439 / 0.458 s |

Twenty observations per cell, paired and alternating order. The p95 is the
19th sorted observation, not a claim of statistical equivalence or a stable
tail estimate. All 160 measured commands and eight seeds succeeded. Neither
seeds nor output checks are included in the measured statistics. Every timed
build was followed by a check of the real executable's printed result, and all
discovery outputs were stable within each tool. Raw samples retain all slow
observations and seeds. The session log archive contains 84 Struo traces.

The discovery commands are related diagnostics, not directly equivalent work:
Struo fingerprints its lowered graph without sources, whereas SwiftPM
describes native targets. Project-local graph/scratch state is deleted outside
each discovery timing; home caches and the operating-system page cache remain
warm. Builds use the normal Struo change tracker and independent worktrees,
homes, and caches. Native SwiftPM builds the product with its native build
system and eight jobs; the Struo package target lowers the product to a signed
app bundle, so these are behavior-equivalent executables, not identical builds.

The interval from Struo's invocation configuration to target analysis had
medians of 726 ms (no-op), 1,344 ms (leaf), and 1,356 ms (core). This interval
includes multiple operations and is not interpreter time. All 20 no-ops
reused the derived graph; 19 rejected the package-level build receipt because
it had no declared outputs, and the first rejected it on an observed output
directory change. Every measured edit re-derived the graph. The leaf app
compile/link action took 134 ms median, and core edits took 120 ms for the
library compiler and 125 ms for the app compile/link action. These intervals
show where to profile further, rather than implying an attainable speedup.

## Rejected expansion shortcut

Paired debug builds at [`04f309f4`](https://github.com/tuist/struo/commit/04f309f4836a599325cc924bf2b306d97687a413)
and that revision plus the saved patch, again on Xcode 26.6 / Swift 6.3.3.
The shortcut skipped the expander when a root had no path dependency or
acquired packages. It preserved both existing passes for path dependencies:
the first pass is bounded and the second pass can continue a deep traversal.

| Scenario | Before median / p95 | Candidate median / p95 | SwiftPM median / p95 |
| --- | ---: | ---: | ---: |
| Cold project discovery diagnostic | 1.220 / 1.460 s | 1.230 / 1.402 s | 0.142 / 0.173 s |
| Warm no-op | 0.959 / 0.996 s | 0.959 / 0.990 s | 0.310 / 0.408 s |
| Warm leaf semantic edit | 1.808 / 2.997 s | 1.755 / 2.900 s | 0.464 / 0.922 s |
| Warm core semantic edit | 1.844 / 1.864 s | 1.846 / 1.928 s | 0.439 / 0.445 s |

All 240 measured commands and 12 seeds succeeded. The candidate and control
had identical discovery digests, and each timed build produced the expected
executable value. The targeted regression failed before the patch, then 44
targeted prelude test selections passed with it. Independent review found no
resolver correctness blocker, but noted that the mocked dispatch regression
does not prove mixed local/remote traversal or cover the depth boundary.

The trial did not demonstrate a consistent gain. The median paired leaf gain
was 10 ms, not the 53 ms difference between the two arm medians. Leaf latency
drifted for all three executables, while discovery and core medians got slightly worse. The
product patch was dropped. `expansion-trial/` retains the patch, exact samples,
machine and executable identities, and 168 verified session logs.

## Optimized published-source baseline

The independently rebuilt, unmodified release binary at
[`a4e3a1a3`](https://github.com/tuist/struo/commit/a4e3a1a34c2bae30c4cf158b851024271012be64)
was faster than native for no-op, but not either semantic edit. This is a new
paired baseline, not a before/after estimate of an adapter change.

| Scenario | Struo release median / p95 | SwiftPM median / p95 |
| --- | ---: | ---: |
| Cold project discovery diagnostic | 0.328 / 0.335 s | 0.131 / 0.134 s |
| Warm no-op | 0.210 / 0.218 s | 0.290 / 0.300 s |
| Warm leaf semantic edit | 0.613 / 0.639 s | 0.451 / 0.475 s |
| Warm core semantic edit | 0.748 / 0.767 s | 0.437 / 0.446 s |

Twenty pairs per case; all 160 timed commands and eight seeds passed their
real output checks. The median interval from invocation configuration to
target analysis was 102 ms (no-op), 352 ms (leaf), and 352 ms (core).
`release-native/` retains the exact samples, binary identity and 84 verified
Struo traces. Use `cargo build --release --locked -p struo-cli --bin struo`
instead of the debug build below to reproduce this baseline.

## Published shared runtime baseline

The unmodified binary at [`3944091b`](https://github.com/tuist/struo/commit/3944091b345d977f61d31f628f0a245d58c8977b)
includes the shared runtime and host-file digest improvements. It still uses
the legacy SwiftPM resolver. A Tuist macOS sandbox with an Apple M5 Pro
(virtual), 8 vCPU and 8 GiB RAM ran the same workloads and toolchain versions
as the previous baseline. Struo reported an action memory budget of about
5.33 GiB.

| Scenario | Struo release median / exploratory p95 | SwiftPM median / exploratory p95 |
| --- | ---: | ---: |
| Cold project discovery diagnostic | 0.284 / 0.310 s | 0.143 / 0.173 s |
| Warm no-op | 0.153 / 0.183 s | 0.311 / 0.386 s |
| Warm leaf semantic edit | 0.577 / 0.641 s | 0.469 / 0.505 s |
| Warm core semantic edit | 0.719 / 0.779 s | 0.453 / 0.478 s |

All 160 timed commands and eight seeds passed. Struo won all 20 no-op pairs
and lost all 20 pairs for each edit case. The median configuration-to-analysis
interval was 39 ms (no-op), 300 ms (leaf) and 302 ms (core). Every no-op reused
the derived graph, and every edit re-derived it. In 19 of 20 no-ops the receipt
reported no declared outputs; one reported a changed host path. These are trace
observations, not a breakdown of interpreter time. `shared-baseline/` contains
all samples, the binary checksum and 84 normalized traces. Do not interpret
differences from the earlier run as paired before/after improvements.

## Immutable prelude reuse comparison

Locally built release binaries at [`e84417df`](https://github.com/tuist/struo/commit/e84417df1e048c61c70fbbe1fa73551ab85c71fe)
and [`5452b869`](https://github.com/tuist/struo/commit/5452b869e25d2c044d6decf466908031d3797c8e)
ran on the same Tuist macOS 26.6.2 arm64 sandbox with Xcode 26.6, Swift
6.3.3, eight vCPUs, and 8 GiB RAM. The latter includes immutable built-in
analysis prelude reuse plus intervening main changes. Both use the legacy
SwiftPM resolver and the shared release build command below.

| Scenario | Before median / exploratory p95 | After median / exploratory p95 | SwiftPM median / exploratory p95 |
| --- | ---: | ---: | ---: |
| Cold project discovery diagnostic | 0.272 / 0.277 s | 0.272 / 0.278 s | 0.136 / 0.143 s |
| Warm no-op | 0.153 / 0.161 s | 0.156 / 0.165 s | 0.300 / 0.329 s |
| Warm leaf semantic edit | 0.566 / 0.685 s | 0.567 / 0.579 s | 0.456 / 0.460 s |
| Warm core semantic edit | 0.707 / 0.723 s | 0.705 / 0.756 s | 0.448 / 0.456 s |

Twenty observations per cell, with all 240 timed commands, 12 seeds and
nine separately recorded revert and clean controls passing. Both Struo arms
returned the same discovery digest and the expected resolved dependency chain.
The two release revisions have similar medians. The leaf p95 improved but
the core p95 worsened. Every edit re-derived the graph on both revisions.
The configuration-to-analysis median remained about 299 ms for core edits.
That interval does not distinguish subprocess time from other discovery work.

`paired-prelude/` contains the comparison and `legacy-current/` retains the
earlier before/native-only run on this sandbox, including the slower early
observations and six passing controls. The exact harness for both runs is
`revert-trial-harness.py.gz`; their metadata records its checksum. Later
harness revisions improve diagnostics if a control fails.

### Where the legacy edit gap starts

In the `5452b869` arm, all 20 leaf and all 20 core edits explicitly logged
resolution-cache invalidation; all 20 no-ops reused the derived graph. From
that invalidation event to the first target-analysis event, the median /
exploratory p95 was 259 / 277 ms for leaf edits and 261 / 283 ms for core
edits. These intervals exclude compile actions but do not isolate the manifest
subprocess from resolver setup, source discovery, or graph lowering.

The legacy resolver admitted source bytes as graph inputs, and its SwiftPM
metadata command also declared the package files as inputs. The new resolver
still admits source bytes and evaluates executable manifests fresh; it then
lowers selected sources separately. Extension-based invalidation or reusing
legacy manifest command results would be unsafe: a `Package.swift` can read a
Swift source file to choose a target, and lowering can read Swift sources to
classify test imports. Any reuse proposed after fresh evaluation should be
tested with an unchanged manifest that selects a different target on a
source-content edit, source addition and removal, and a test file switching
between `XCTest` and `Testing`. The existing semantic edits and clean controls
measure the warm loop but do not cover those graph-changing edits.

## Combined resolver: blocked before timing

On Tuist macOS 26.6.2 arm64 with Xcode 26.6 and Swift 6.3.3, a release
binary built from [`667fb3c5`](https://github.com/tuist/struo/commit/667fb3c5a03e3dbc88f11ef3194fa9ccc215561d)
failed its first seed: SwiftPM rejected `/dev/null` as its explicit netrc
file during confined `dump-package`. A local trial supplied an empty regular
netrc as a declared input and attempted to lower local-only packages directly
after selection. It passed the netrc check, but SwiftPM's manifest compiler
then tried to write its module cache under the isolated HOME, which the
read-only action denied. The trial never reached local lowering.

Neither run reached timed commands or native SwiftPM, so there is no paired
result, median, or p95 for this resolver. Both attempts used `--native
--rounds 20 --skip-discovery`; cold read-only discovery is not a substitute
for evaluating the deferred manifest actions. `confined-manifest/` records
both failed seed rows, normalized traces, and binary and harness hashes.

The trial was not landed. Its empty-file producer also failed review: on a
cache miss a pre-existing linked output could redirect the write to another
file. A follow-up needs to provision the empty netrc and compiler cache
inside private action storage without weakening network denial, workspace
write protection, or fresh manifest evaluation. Validate that on the real
toolchain before resuming the no-op and semantic edit comparison.

## Reproduce

### Fixed resolver release baseline

Release [`0aa7a51f`](https://github.com/tuist/struo/commit/0aa7a51fde2ef170a376d99332df41231f13ff4e)
and native SwiftPM ran on the same Tuist macOS 26.6.2 arm64 sandbox with
Xcode 26.6, Swift 6.3.3, eight vCPUs, and an explicit canonical macOS SDKROOT.
The new resolver's cold read-only query does not settle deferred manifest
actions, so this run uses `--skip-discovery` and reports no cold comparison.

| Scenario | Struo median / exploratory p95 | SwiftPM median / exploratory p95 |
| --- | ---: | ---: |
| Warm no-op | 7.901 / 8.247 s | 0.295 / 0.324 s |
| Warm leaf semantic edit | 8.049 / 8.185 s | 0.439 / 0.448 s |
| Warm core semantic edit | 8.195 / 8.409 s | 0.431 / 0.466 s |

All 120 timed runs, six seeds, and twelve controls passed, including
`12 → 49 → 12` when adding and removing one source without editing any
existing file. Struo lost all 60 timed pairs. The median interval from
session start to graph target analysis was 2.69–2.73 s across the three
scenarios. The separately logged fresh manifest action took 2.32–2.36 s
at the median. Neither interval alone explains the full runtime. The
`fixed-paired/` directory retains all rows, normalized traces, and hashes.

### Selective resolver startup baseline

Release [`1acf1903`](https://github.com/tuist/struo/commit/1acf1903a3bf8775c3a5dcf4903a24586e94e6af)
includes the built-in export index and selective resolver loading. The run
used the same toolchain, fixture, and options as `fixed-paired/`, with 20
paired observations per warm scenario. Separate runs do not isolate the
effect of the startup changes.

| Scenario | Struo median / exploratory p95 | SwiftPM median / exploratory p95 |
| --- | ---: | ---: |
| Warm no-op | 8.318 / 9.699 s | 0.312 / 0.371 s |
| Warm leaf semantic edit | 8.584 / 8.788 s | 0.468 / 0.499 s |
| Warm core semantic edit | 8.305 / 10.262 s | 0.448 / 0.544 s |

All 120 timed commands, six seeds, and twelve controls passed. The no-op
trace medians were 2.775 s before graph target analysis, 2.346 s from there
to manifest completion excluding its logged execution time, and 2.569 s
for manifest execution. The first two intervals do not isolate individual
probes. `selective-paired/` retains all rows, including a 13.922 s no-op,
normalized traces, and the binary and harness hashes.

### Rejected local lowering fusion

The release control was [`d03b6cc5`](https://github.com/tuist/struo/commit/d03b6cc53e5a4b1c0cf15f90bd2d5839017446fa).
The candidate built the same revision with only `lowering-fusion/production.patch.gz`
applied. When all selected sources were local, it ran lowering in the
selection continuation rather than scheduling another deferred expansion.
Acquired sources retained the existing deferred reads. The run used the
same toolchain and options as `selective-paired/`.

| Scenario | Control median / p95 | Candidate median / p95 | SwiftPM median / p95 | Paired median change; candidate wins |
| --- | ---: | ---: | ---: | ---: |
| Warm no-op | 7.785 / 8.147 s | 7.784 / 8.129 s | 0.290 / 0.298 s | −45 ms; 11/20 |
| Warm leaf edit | 7.884 / 7.989 s | 7.876 / 8.011 s | 0.426 / 0.435 s | −14 ms; 11/20 |
| Warm core edit | 8.072 / 8.185 s | 8.026 / 8.187 s | 0.422 / 0.432 s | −29 ms; 13/20 |

P95s are exploratory. Paired change is the median of candidate minus
control within the same round. All 180 timed commands, nine seeds and 18
controls passed, including `12 → 49 → 12` for source add and removal in
each arm. Import-only and acquired-source replay were not tested on macOS.
The candidate did not materially improve warm times, and both edit p95s
were slightly slower, so it was removed. `lowering-fusion/` retains the raw
rows, normalized traces and binary and harness hashes. No cold read-only
comparison was run.

#### Where the warm no-op spends its time

The 20 uninstrumented release control no-ops ran exactly one uncached
`swiftpm-manifest` command each. From the session traces, median phase
times were:

| Phase | Median |
| --- | ---: |
| Session start to concrete target analysis, including workspace resolver probes | 2.766 s |
| Target analysis to confined manifest spawn, including metadata probes and pre-spawn setup | 2.163 s |
| Confined `swift package dump-package`, spawn to completion | 2.290 s |
| Manifest completion to settled selection, no external dependencies | 0.002 s |
| Selection completion to session end, including lowering, cached actions and teardown | 0.549 s |
| Outside the logged session | 0.007 s |

The phase medians are calculated separately, not from one representative
run. Three separate process-tree samples on the same release binary and
warm fixture saw four long, sequential `swift-frontend` processes before
`dump-package`. They match the Foundation locations and configuration
captures in the workspace resolver and again in metadata analysis. Their
summed first-to-last observed lifetimes were 3.98–4.61 s. This is the
largest measured component, not four manifest evaluations. Inside the
manifest command, four sequential `xcrun` children alone were visible for
1.25–1.37 s in total; the manifest compiler/frontend and linker ran late in
that command. Those estimates come from polling, exclude missed lifetimes,
and are not additive to the phase table. The sample used `/bin/ps -axww -o
pid=,ppid=,comm=` with 12 ms sleeps between snapshots, but actual snapshot
intervals were longer. It cannot isolate Seatbelt startup, short-lived
manifest execution, or Struo CPU time. `process-samples.txt` retains the
diagnostic process lifetimes; its perturbed wall times are not benchmark
samples. Native runs showed no sustained manifest compiler or manifest
executable in these samples.

Native SwiftPM first tries the llbuild `PackageStructure` target and
reuses the on-disk build description when the structure and traits still
match. If SwiftPM needs to load a manifest, it tries its in-process parsed
cache and SQLite `MANIFEST_CACHE` before compiling and executing a miss.
The database key includes package identity and location, manifest bytes,
tools and SwiftPM versions, cacheable environment and manifest flags.
Neither that key nor the package structure check is a complete record of
arbitrary files the executable manifest can read. Struo's confined
original-path command deliberately uses `--manifest-cache none`; copying
the native key would not preserve Struo's freshness contract. The four
configuration probes are a distinct optimization target, as long as the
two fresh observations and their policy checks remain independent.

#### Cheaper toolchain commands do not return configuration facts

On the same Tuist Mac, six direct invocations per command across a baseline
and a `CFFIXED_USER_HOME` override gave medians of 50 ms for
`swift -print-target-info`, and 3 ms each for `xcrun --find swift` and
`xcrun --sdk macosx --show-sdk-path`. All three outputs were unchanged by
the override, while Foundation reported different home, Library and cache
paths. None of the three commands captures registry configuration files,
permission modes, directory entries or aliases. The direct Foundation
control used a warm, unconfined module cache, so its startup time cannot
stand in for a confined probe. `probe-batching/alternative-probes.jsonl`
retains the direct command outputs and timings.

SwiftPM's [`UserToolchain`](https://github.com/swiftlang/swift-package-manager/blob/5f6969f5b083b4415632114d4897c6f820761a7f/Sources/PackageModel/UserToolchain.swift#L186-L220)
uses these mechanisms for compiler and runtime discovery. Bazel
[`rules_swift`](https://github.com/bazelbuild/rules_swift/blob/d27e50307ac9f818298f5c845f0cd058e48c1c5f/swift/toolchains/xcode_swift_toolchain.bzl#L371-L445)
uses the selected Xcode developer and SDK directories for compiler inputs.
Neither is a substitute for observing Foundation user locations and the
configuration files under those locations.

#### Batch each fresh observation independently

The paired release used the same pinned `d03b6cc5` control, Xcode 26.6,
Swift 6.3.3, fixture, and harness options as the lowering fusion trial.
The candidate was built from that revision with only
`probe-batching/production.patch.gz` applied. Each caller gets its own
confined probe for Foundation locations and the initial configuration
capture. A nonempty legacy or fingerprint follow-up still runs separately.
No result is shared between callers, and the manifest action is unchanged.

| Scenario | Control median / p95 | Batched median / p95 | SwiftPM median / p95 | Paired median change |
| --- | ---: | ---: | ---: | ---: |
| Warm no-op | 7.788 / 8.050 s | 5.729 / 6.157 s | 0.294 / 0.301 s | −2.061 s |
| Warm leaf edit | 7.887 / 8.142 s | 5.801 / 5.958 s | 0.428 / 0.437 s | −2.120 s |
| Warm core edit | 8.021 / 8.134 s | 5.968 / 6.126 s | 0.421 / 0.427 s | −2.040 s |

P95s are exploratory. The candidate won all 60 Struo pairs and lost all
60 against native. All 180 timed commands, nine seeds, and 18 controls
passed, including `12 → 49 → 12` for source membership in all three arms.
Raw samples include the 10.282 s control leaf outlier. There is no cold
read-only comparison. On no-ops, the median before target analysis fell
from 2.679 to 1.656 s, and from target analysis to manifest spawn from
2.156 to 1.118 s. Both arms ran one fresh manifest command on every no-op;
its median stayed at 2.29 s.

`probe-batching/` retains the patch, raw rows, normalized session traces,
and hashes. A separate direct macOS probe checked changed file bytes on
consecutive calls, permissions, an absent path, exact directory entries,
and rejection of a symbolic link and a 65,537-byte file. The timed Struo
runs exercised the actual confined commands. Single-run reuse between
callers was not tested: it would replace the second fresh observation
with earlier evidence, contrary to the current policy.

#### Compiler version probe reuse (not adopted)

On the pinned `74a9f73b51c7495c95042c98640c03c96a9fb889` source, the
compiler identity probe and the SwiftPM tools-version probe run the same
absolute compiler with different environments. A process microbenchmark
on Xcode 26.6 (17F113), macOS 26.6.2 arm64, and Swift 6.3.3 measured 20
randomized-order pairs per environment after one untimed pair. The explicit
developer control selects the same Xcode installation; it is not a test of
another toolchain. The stock probes gave identical stdout and exit status in
all 120 pairs. An invalid ambient SDK produced a warning only in the identity
probe; it did not change the version or exit status. Successful production
probes use stdout, so this diagnostic difference alone would not reject reuse.

| Developer path | Ambient SDKROOT | Identity median / p95 | SwiftPM median / p95 |
| --- | --- | ---: | ---: |
| Discovered | Unset | 62.79 / 73.60 ms | 63.67 / 84.92 ms |
| Discovered | Valid | 60.86 / 100.70 ms | 59.74 / 119.31 ms |
| Discovered | Missing | 56.87 / 65.67 ms | 57.38 / 86.83 ms |
| Explicit | Unset | 60.59 / 81.12 ms | 59.00 / 61.62 ms |
| Explicit | Valid | 64.08 / 161.53 ms | 62.18 / 126.30 ms |
| Explicit | Missing | 64.24 / 96.97 ms | 63.55 / 89.81 ms |

P95s use nearest rank and are exploratory. The measured cost of one
process is not an end-to-end speedup. Reusing the identity probe would
change dependency eligibility for a permitted explicit developer layout
whose compiler wrapper reports a different version when `SDKROOT` is
set. Local Linux already coalesces matching commands; worker identities do
not carry a version banner. The two probes remain unchanged. No candidate
binary or native build was timed in this microbenchmark.

`compiler-version/samples.jsonl.gz` retains every pair, including slower
samples. Reproduce with `python3 compiler-version/measure.py <source-sha>`
from this directory on the pinned Xcode runner.

### Commands

On the same Xcode version, build each Struo revision from source and copy each
binary outside the checkout before changing revisions. Point `PATH` at real
CMake/Ninja programs if a sandbox provides inactive shims.

```sh
MISE_DISABLE_TOOLS=pipx:pytest CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=6 \
  mise exec rust@1.99.0 -- cargo build --locked -p struo-cli --bin struo

python3 benchmarks/warm-loop/swiftpm/measure.py \
  --before /path/to/struo-before --native --rounds 20 --output /path/to/new-directory
```

Pass `--after` for paired before/after runs (with optional native comparison).
For the debug candidate, decompress `expansion-trial/candidate.patch.gz` and
apply it at the pinned control revision before rebuilding the second binary.
The shared baseline used `MISE_DISABLE_TOOLS=pipx:pytest CARGO_BUILD_JOBS=6
mise exec rust@1.99.0 -- cargo build --release --locked -p struo-cli --bin struo`.
The historical results used the pre-review harness preserved as
`historical-harness.py.gz`. Its digest-only discovery check is weaker than the
current harness: it did not independently validate the resolved target edges.
Trace copies normalize sandbox paths, UUIDs and timestamps relative to the
first event in each session. They retain all events and timing intervals.

The current harness retains failed timed attempts before aborting, and checks
the resolved discovery dependency chain outside the timer. The timed edits
are successive and one-way. After timing, the current harness reverts each
edit sequence in its own warm worktree and checks both results against an
independent clean build. Those controls are retained separately and were not
collected for the historical runs above. They do not cover source removals,
manifest changes, or dependency changes.

No downloads are needed during the measured commands. Use `--without-tracker`
only as a diagnostic that forces Struo to do more discovery work, not as a
substitute for the normal warm comparison. Use `--skip-discovery` if a
revision deliberately does not support cold read-only graph queries.
Pass `--source-membership-controls` to verify a separate warm worktree
before, during, and after adding one Swift file. A more specific overload
in the new file changes the executable's output without changing any
existing source or manifest. These runs are recorded as controls, not timed
samples used for the median or p95.

## Source references

- SwiftPM 6.3.3 [`getBuildDescription`](https://github.com/swiftlang/swift-package-manager/blob/5f6969f5b083b4415632114d4897c6f820761a7f/Sources/Build/BuildOperation.swift#L287-L319)
  has a package-structure check before reusing the persisted build description.
  Its [`ManifestLoader.CacheKey`](https://github.com/swiftlang/swift-package-manager/blob/5f6969f5b083b4415632114d4897c6f820761a7f/Sources/PackageLoading/ManifestLoader.swift#L1016-L1077)
  includes manifest bytes, versions, environment and flags. That does not prove
  arbitrary executable manifests are pure or make a persistent result safe to
  reuse under Struo's contract.
- Bazel [`rules_swift`](https://github.com/bazelbuild/rules_swift/blob/d27e50307ac9f818298f5c845f0cd058e48c1c5f/swift/internal/compiling.bzl#L960-L1005)
  receives declared sources, toolchain and compilation settings before creating
  the worker request. This is not a SwiftPM manifest evaluator and says nothing
  about when executable manifest discovery can be skipped.
- Buck2 [`swift_compilation.bzl`](https://github.com/facebook/buck2/blob/0f967e6b3c0086d8fcfc9a7da2589bc4380d2428/prelude/apple/swift/swift_compilation.bzl#L569-L623)
  explicitly separates incremental vs split module/object execution and rejects
  an incompatible content-based output layout. Those are compiler-execution
  choices, separate from adapter discovery.
