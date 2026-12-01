# Mix discovery and warm compilation

This is a local orchestration benchmark, not a shared-cache or release benchmark.
The fixture is Decimal 2.3.0 at
[`592d59ac`](https://github.com/ericmj/decimal/commit/592d59ac4474933f91cdc3e8e037f137f7e008b0)
with Elixir 1.20.4 and OTP 29.1.1. Decimal has no active production dependencies.
Its development/test declarations still require Hex to be installed; the runs use
the orb's mise-provided Hex 2.7.0 archive with `HEX_OFFLINE=true`.

## Method

Run from the Struo checkout with the pinned mise tools and Hex archive available:

```sh
mise exec -- bash -c 'python3 benchmarks/mix-discovery/run.py /tmp/mix-pairs \
  --hex-archives "$MIX_ARCHIVES" --struo before=/path/to/before \
  --struo after=/path/to/after --trace'
```

Each arm gets its own live checkout, home, local CAS and Struo session logs. Struo's
background change tracker is disabled. Each Struo arm discovers the native Mix
project without a Struo manifest. The native arm uses `mix compile --no-deps-check`;
its native build tree is retained and it is not forced to recompile. All arms
build with `MIX_ENV=prod`. The harness seeds every arm, then rotates trial order
through permutations and measures 20 no-ops and 20 semantic edits per arm.
Each edit changes the body of the same function in Decimal's main module. It
applies identical source bytes to every arm and waits outside the timer before
editing to avoid accidentally measuring Mix's same-second stale-output case.
A separate BEAM process checks the expected value from the produced artifact
after every build, outside the timer. Seeds, these checks and strace controls
are not included in latency summaries.

Report medians and exploratory nearest-rank p95, not statistical equivalence.
`samples.jsonl` retains the individual wall times and source hashes. `raw.tar.gz`
contains the build output, behavioral-check output, Struo session logs and
the separate exec traces with machine-local path prefixes aliased. `meta.json` records the binaries by SHA-256 and tool
versions. All measured samples are kept, including losses. This is a small
single-package workload with no network shaping; it says nothing about larger
dependency graphs, remote builds, or macOS.

## Source controls

- [Mix's Elixir compiler at v1.20.4](https://github.com/elixir-lang/elixir/blob/759443e724f55bf58e71c0603644e99058918d52/lib/mix/lib/mix/compilers/elixir.ex#L394-L469)
  gates some digest checks on mtime, records checkpoint state around partial
  writes and removes stale modules. Retaining an arbitrary `_build` directory or
  deleting `--force` is not equivalent to Struo's current clean build and content
  validation.
- [Mix's compile orchestration](https://github.com/elixir-lang/elixir/blob/759443e724f55bf58e71c0603644e99058918d52/lib/mix/lib/mix/tasks/compile.all.ex#L17-L90)
  takes a build lock, loads dependency/application metadata and runs configured
  compiler callbacks. Graph-only declaration evaluation is separate from those
  compiler callbacks.
- [Mix's dependency fetcher at v1.20.4](https://github.com/elixir-lang/elixir/blob/v1.20.4/lib/mix/lib/mix/dep/fetcher.ex)
  separates dependency convergence from fetching. [Hex's repository policy at
  v2.7.0](https://github.com/hexpm/hex/blob/v2.7.0/lib/hex/repo.ex) supplies the
  public key and signature and origin verification settings when reading registry
  records. Skipping an unused query does not bypass those checks on active edges.
- [Bazel's rules_elixir bytecode action](https://github.com/bazelverse/rules_elixir/blob/8e13ada66e2abcea001256346acaeb06f97f1eb5/private/elixir_bytecode.bzl)
  uses declared data, sources, dependency files and toolchain runfiles with an
  `elixirc` action. Its [Mix archive rule](https://github.com/bazelverse/rules_elixir/blob/8e13ada66e2abcea001256346acaeb06f97f1eb5/private/mix_archive_build.bzl)
  builds offline under an isolated home with explicit deps and toolchain inputs;
  neither is a reference for reusing a mutable native build tree.

## Initial profile

The `initial/` control uses origin/main at
[`1ebb59e1`](https://github.com/tuist/struo/commit/1ebb59e1a8509fe82a8d579e8994cb0722eec5d3),
before the incoming Mix dependency resolver and shared execution changes. It
uses a source-built optimized CLI with release debug info and LTO disabled,
16 codegen units, and rustc 1.99.0. The separate exec trace distinguishes the
declaration probe from toolchain version/Mix home probes and the actual compile.
This run predates the harness's enforced cache override, private homes and exact
production BEAM paths. No user Struo config was present, and the test checked the
sole Decimal BEAM in each tool's output tree. Later runs apply the stricter checks.
Do not compare this block directly to a later candidate measured in a separate
block; use the alternating before/after/native run on the candidate's base.

Wall seconds on a 16-vCPU AMD EPYC Linux orb (20 pairs per scenario):

| Scenario | Native Mix median / p95 | Struo median / p95 |
| --- | ---: | ---: |
| No-op | 0.344 / 0.573 | 2.207 / 3.070 |
| Semantic warm edit | 0.647 / 0.849 | 2.686 / 3.060 |

The separate warm-edit trace starts 11 BEAM processes in Struo versus one in
native Mix. Struo evaluates the declaration and lock graph, starts version and
Mix-home/Hex discovery probes (some twice), then runs the action's actual
compile. This is a process count, not an attribution of the timed wall seconds.
Validation found one compile cache hit in each Struo no-op and one compile
miss in each warm edit. All 84 behavioral checks succeeded, including two seeds
and two traced edits. All 42 pairs use identical source bytes. The raw archive
contains 212 records and has SHA-256
`9c4c6139425831cb953b9a5008746a7433a55085a83714764a1346ee00040668`.

On the same toolchain, a separate one-module native probe changed an integer
body from `1` to `2` without changing source length or mtime. Native `mix
compile` returned success and left the BEAM returning `1`; `mix compile
--force` rebuilt it to return `2`. That probe is a correctness control, not
part of the Decimal timings.

## Runtime-only declaration lookup

`runtime-only/` compares [`04f309f4`](https://github.com/tuist/struo/commit/04f309f4836a599325cc924bf2b306d97687a413)
with that commit plus the runtime-only lookup change, using the same build
profile and a single interleaved run. The before and after binaries use the
same Rust toolchain and differ only in the Mix prelude. All 126 builds and
behavior checks succeeded, including three seeds and three traced edits. Both
Struo arms had exactly 20 compile hits on no-ops and 20 misses on timed edits.
The archive retains 339 records, SHA-256
`e5c637cacf842a46fa39a60e1d4567dd25a9bb59183e6b9b52a3aa0691c88e8c`.

| Scenario | Native Mix median / p95 | Before median / p95 | After median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.303 / 0.468 s | 1.834 / 2.493 s | 1.825 / 2.476 s |
| Semantic warm edit | 0.549 / 1.291 s | 2.450 / 5.627 s | 2.371 / 5.632 s |

The paired change saved a median 0.002 s on no-ops and 0.055 s on edits, with
11 and 13 faster rounds out of 20 respectively. Warm-edit exploratory p95
increased slightly. This does not establish a material full-build win or native
parity. Both Struo edit traces start 11 BEAM processes. After the change the
version commands disappear *before* the native metadata evaluation but still
run in the subsequent lock graph lookup, which previously shared those results
within that phase. Compile analysis and the compile command are unchanged.

The targeted graph-query regression fails before the change and passes after
it. It checks that only `elixir` and `erl` are resolved, that no Elixir version
command runs, and that a second query observes an external declaration input
change with identical `mix.exs` bytes. It does not certify warm build receipt
invalidation for undeclared inputs.

The separate `query.json` control timed 20 alternating `struo --format json
query targets` pairs on the bundled dependency-free native Mix example, with
the example's Struo manifest removed and `MIX_ENV=prod`. Every query listed the
production target. Median / exploratory p95 fell from **0.576 / 0.646 s** to
**0.359 / 0.418 s**. This control compares Struo graph queries only, not native
builds. A same-checkout build control reused the exact compile action digest
across the before and after binaries.

## Rerun on the published shared baseline

`shared-main/` uses the same release build settings and compares
[`3944091b`](https://github.com/tuist/struo/commit/3944091b345d977f61d31f628f0a245d58c8977b)
with the same tree plus the shipped Mix change
([`cb8516ba`](https://github.com/tuist/struo/commit/cb8516ba09cd2c8e24f8180c085b3c4b9f69d27f)).
The binaries were built from a detached baseline worktree, before and after
cherry-picking the Mix change. Their source states were `3944091b` and
`327f76c76a140a325144cec571473c09e6a3d51e` respectively. The trace and timing
method are unchanged; no results from different runs are pooled.

| Scenario | Native Mix median / p95 | Shared baseline median / p95 | Shared plus Mix change median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.264 / 0.300 s | 1.665 / 1.812 s | 1.665 / 1.907 s |
| Semantic warm edit | 0.501 / 0.587 s | 2.151 / 2.639 s | 2.217 / 2.440 s |

Each cell has 20 builds. All 126 exact production BEAM checks passed,
including the seeds and traced controls. The 42 groups had identical edits
across all three arms. Each Struo arm had 20 compile cache hits on no-ops and
20 misses on timed edits. Both Struo traces still start 11 BEAM processes.
The warm-edit median and no-op p95 regressed; the edit p95 fell. These data
do not show a material full-build improvement, and Struo still trails native
Mix on both cases. The raw archive retains 339 records, SHA-256
`4f69eae0232a9d872868c54fe0d66d1a743326e5b54fc07cb2f66746ac996516`.

## Explicit target before the combined resolver

[`explicit-e84417df/`](explicit-e84417df/) compares native Mix to the explicit
`mix_project` target. The author's build record identifies published Struo source
[`e84417df`](https://github.com/tuist/struo/commit/e84417df1e048c61c70fbbe1fa73551ab85c71fe).
The Struo arm used `--explicit --trace` with the pinned harness above. The
binary was built with `mise exec -- env CARGO_PROFILE_RELEASE_DEBUG=0
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo
build --release --bin struo -j 6` on a 16-vCPU AMD EPYC Linux orb.
The harness records the supplied binary's SHA-256, but does not independently
verify its source revision or build command.

| Scenario | Native Mix median / p95 | Explicit Struo median / p95 |
| --- | ---: | ---: |
| No-op | 0.385 / 0.427 s | 2.305 / 2.463 s |
| Semantic warm edit | 0.624 / 0.721 s | 2.716 / 3.178 s |

Each cell has 20 builds. All 84 production BEAM checks passed, including seeds
and traced controls. All 42 pairs had identical source bytes, and Struo logged
20 compile cache hits on no-ops and 20 compile misses on edits. The raw archive
retains 212 records, SHA-256
`70f59b86f2c9ccce4b53678286f2e1ea1aaf1c28d7ccf1e1fb7be1a18ac33c09`.

The explicit target did not isolate action analysis. Its edit trace still
starts 11 BEAM processes: native declaration evaluation, legacy lock analysis,
two sets of four toolchain probes, and the compile action. Native Mix starts
one. This process count does not apportion the wall time. No probe behavior
changed in this run, and there is no before/after optimization or native parity
claim. Remeasure on the combined resolver before deciding which probes to reuse.

## Paired run with immutable prelude reuse

[`explicit-prelude-reuse/`](explicit-prelude-reuse/) interleaves native Mix
with the two explicit Struo builds in a single run. The author's build record
identifies the same `e84417df` binary as before and a new binary from published
[`5452b869`](https://github.com/tuist/struo/commit/5452b869e25d2c044d6decf466908031d3797c8e),
which includes immutable built-in prelude reuse. Both used the release build
command above. The harness records their SHA-256 hashes. This compares whole
revisions, not an isolated cherry-pick.

| Scenario | Native Mix median / p95 | Before median / p95 | With prelude reuse median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.372 / 0.393 s | 2.212 / 2.366 s | 2.216 / 2.355 s |
| Semantic warm edit | 0.616 / 0.671 s | 2.560 / 2.936 s | 2.727 / 3.318 s |

Each cell has 20 builds. All 126 production BEAM checks passed, including
seeds and traced controls. All 42 groups had identical source bytes. Each
Struo arm has 20 compile hits on no-ops and 20 misses on timed edits. The raw
archive retains 339 records, SHA-256
`7369d37cd8e8f05f5be1e4d04182f95a47144917781e49e15bcbe0b9bb4efad2`.

The newer Struo revision was faster in 9 of 20 no-op rounds and 5 of 20 edit
rounds. No-op timing was similar; edit median and exploratory p95 were higher.
Both Struo edit traces still start 11 BEAM processes, versus one for Mix.
This run does not show a Mix speedup or isolate the timing effect of prelude
reuse. The combined resolver and host-probe changes were not in either binary.

## Linux compatibility check after the combined resolver

The optimized Linux build from published
[`667fb3c5`](https://github.com/tuist/struo/commit/667fb3c5a03e3dbc88f11ef3194fa9ccc215561d)
failed before the first Struo sample in both discovery modes. The
[native](combined-linux-blocked/native.json) and
[explicit](combined-linux-blocked/explicit.json) diagnostics both report that
Landlock ABI 1 is required to enforce read-only execution. The diagnostics
do not identify the underlying syscall error. The resolver did not fall back
to executing the declaration without confinement. These failed seeds produce
no post-integration Linux timings.

## Paired macOS run after the combined resolver

The [native-discovered](combined-macos-native/) and
[explicit-target](combined-macos-explicit/) runs each interleave three arms
on one 8-vCPU arm64 Tuist macOS sandbox. The comparison is pinned by the binary
hashes in `meta.json`. The source revisions (`5452b869` and `667fb3c5`) and build
settings (the Linux release profile above, with `-j 5`) are author-reported,
not independently verified by the harness. These macOS measurements are not
additional samples from the Linux runs. Use Python 3.11 or newer; `--trace`
requires Linux `strace`. Add `--explicit` for the explicit-target case.

| Struo target selection | Scenario | Native Mix median / p95 | Before median / p95 | Combined median / p95 |
| --- | --- | ---: | ---: | ---: |
| Native discovery | No-op | 0.243 / 0.340 s | 1.584 / 2.104 s | 2.446 / 3.145 s |
| Native discovery | Semantic warm edit | 0.452 / 0.493 s | 2.050 / 2.252 s | 2.893 / 3.085 s |
| Explicit target | No-op | 0.236 / 0.242 s | 1.532 / 1.559 s | 1.720 / 1.811 s |
| Explicit target | Semantic warm edit | 0.437 / 0.485 s | 2.009 / 2.036 s | 2.237 / 2.328 s |

Each cell has 20 builds. All 246 production BEAM checks passed, including
the six seeds. Each run has 41 groups with identical source bytes and each
Struo arm logged 20 compile hits on no-ops and 20 misses on edits. Each raw
archive contains 328 records. Their SHA-256 hashes are:

- Native discovery: `25f64051e9d279990af40055ddc9e6486906ea253ce8369b6cc90e27613e361e`
- Explicit target: `b148f6d760421fab348d6d80f77f9c2580bc102b31b4aade2feae579b3fe174c`

The combined revision was slower in both selections. This measures the whole
revision and does not attribute the increase to any one resolver action,
confinement mechanism, or toolchain probe. The native-discovered and explicit
runs were separate blocks, so compare arms within each block.

The separate [process samples](combined-macos-native/process-samples.jsonl)
have eight observed BEAM processes matching toolchain probe signatures in the
native-discovered warm no-op. The three original rows are the seed, no-op and
edit; they do not include cache events or binary hashes. To make a fresh
capture from a prepared checkout, run the [sampler](combined-macos-native/sample-processes.py)
as `sample-processes.py <new-output.jsonl> <trial-id> <struo-binary> --format json build`.
Process sampling can miss short launches and perturbs the build. Its durations
are not part of the paired latency series and do not measure the savings from
caching probes.

## Runtime-only Hex repository lookup

[`hex-runtime-only/`](hex-runtime-only/) compares native Mix, the Struo binary
built from `eb700fc3`, and that checkout with the runtime-only Hex repository
lookup. Both Struo binaries used the release settings above with `-j 5` on one
8-vCPU arm64 Tuist macOS sandbox. The build inputs and recipe are author-reported;
the harness pins the binaries by SHA-256. This run used native discovery.

| Scenario | Native Mix median / p95 | Before median / p95 | Runtime-only median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.250 / 0.487 s | 2.366 / 4.303 s | 1.872 / 3.306 s |
| Semantic warm edit | 0.435 / 0.467 s | 2.687 / 2.829 s | 2.195 / 2.310 s |

The candidate was faster in all 20 pairs in each scenario. Median paired
savings were 0.561 s for no-ops and 0.476 s for edits. It still trails native
Mix. All 123 production BEAM checks passed. All 41 groups used identical source
bytes; each Struo arm logged 20 compile hits and 20 misses. The 328-record raw
archive SHA-256 is `6c380b68671e351f0d175e40279e633c6a3f81429e1472890ecdd541e9653d77`.

The repository query still runs the current Elixir executable with the same
Hex settings. In a separate control, the exact query rejected an empty archive
directory, loaded Hex 2.7.0 from a provisioned directory, and rejected disabled
registry verification even with Hex installed. The change does not alter archive
lookup, executable project declaration evaluation, or compile cache identity.

## Demand-driven repository policy

[`demand-driven-repository/`](demand-driven-repository/) compares native Mix,
Struo at [`ced05c7f`](https://github.com/tuist/struo/commit/ced05c7fa34b206be5fd96f5e8a334c0e93d7bba),
and that checkout with the demand-driven repository query. Both Struo binaries
used the release settings above with `-j 5` on the same 8-vCPU arm64 Tuist macOS
sandbox. A separate baseline no-op process sample saw eight BEAM processes and
no compile. The sampler perturbs wall time; its timings are not paired samples.

| Scenario | Native Mix median / p95 | Before median / p95 | Demand-driven median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.233 / 0.237 s | 1.664 / 1.751 s | 1.520 / 1.591 s |
| Semantic warm edit | 0.426 / 0.463 s | 2.155 / 2.240 s | 2.002 / 2.105 s |

The candidate won 19 of 20 pairs in each case. Median paired savings were
0.130 s on no-ops and 0.182 s on edits. Decimal has no active production
dependencies, so this run does not measure the extra deferred round for active
external packages. Native Mix remains faster in both cases. All 123 builds
passed the production BEAM behavior checks; every trial group used identical
source bytes. The 328-record raw archive SHA-256 is
`be20e220f7bdbae8c6765ce806e2bf3cce1871b71d1a599e27d07e5ca1333143`.

Outside the timed runs, the candidate built Decimal with `MIX_ENV=test` and
`HEX_OFFLINE=true`, using the locked StreamData archive from a private Hex
cache. A warm rerun in the same checkout with `HEX_UNSAFE_REGISTRY=1` failed
with the required registry signature and repository origin verification error.

## Selective resolver baseline

[`selective-resolver-baseline/`](selective-resolver-baseline/) measures main at
[`1acf1903`](https://github.com/tuist/struo/commit/1acf1903a3bf8775c3a5dcf4903a24586e94e6af),
which includes the prebuilt export index and selective built-in resolver loading.
The release binary used the same settings as above on an 8-vCPU arm64 Tuist
macOS sandbox. The 20 interleaved trials per scenario compare this checkout with
native Mix, not with a pre-index binary.

| Scenario | Native Mix median / p95 | Current Struo median / p95 |
| --- | ---: | ---: |
| No-op | 0.258 / 0.303 s | 1.589 / 1.773 s |
| Semantic warm edit | 0.600 / 0.983 s | 2.766 / 3.829 s |

All 82 production BEAM behavior checks passed. A separate, untimed no-op process
sample saw seven BEAM processes, including Elixir and Mix version probes, and no
compile. Raw evidence retains all trials (205 records, SHA-256
`faea60a2b484b320c232dbb837995561b8d2650c192f2981af5f8d267f96f344`).

## Rejected legacy probe removal

[`rejected-legacy-probe/`](rejected-legacy-probe/) repeats the 20-round paired
protocol on the same sandbox, with native Mix, the same baseline binary and a
candidate that used only the host Elixir runtime in the legacy live lock reader.
Review found that the active resolver defers manifest evaluation, while the
explicit graph-file path returns a snapshot before reaching that probe. The
candidate is not a production optimization and was discarded.

| Scenario | Native Mix median / p95 | Before median / p95 | Candidate median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.231 / 0.239 s | 1.406 / 1.462 s | 1.403 / 1.492 s |
| Semantic warm edit | 0.425 / 0.477 s | 1.893 / 2.029 s | 1.876 / 1.946 s |

The candidate lost 8 of 20 pairs in each scenario and had a worse no-op p95.
The same baseline binary was substantially faster in this trial than in the
first run, so cross-trial differences are not attributed to code. All 123
production BEAM checks passed. The raw archive contains 328 records (SHA-256
`f355740c5f2bce6f44a0d274cd870f338e5a97c88f706640c2b2d84ffec6fd9f`).

## No-op phase attribution

Medians below come from all 20 Struo session logs in the selective-resolver
baseline, aligned to the outer wall time. Per-phase medians need not sum to the
1.589 s wall median. The two pre-action windows include Starlark and process
time; the logs do not time each individual host probe.

| Wall-clock interval | Median |
| --- | ---: |
| Outside the logged session, including process startup and exit | 8 ms |
| Session start to native project selection | 13 ms |
| Native project selection to graph analysis, including native Mix discovery | 258 ms |
| Graph analysis to first manifest subprocess, including BEAM toolchain probes | 682 ms |
| Fresh native manifest subprocess | 284 ms |
| Between manifest subprocesses | 1 ms |
| Fresh projected manifest subprocess, including comparison | 283 ms |
| Graph continuation, cache checks and session teardown | 14 ms |

The separate process sample saw seven BEAM instances: native project
discovery, `elixir --version`, `elixirc --version`, `mix --version`, the
Mix-home/Hex probe, and the two fresh manifest checks. The Elixir and Mix
version processes also report the underlying OTP runtime; no dedicated OTP
version or compile BEAM was observed. This is sampling, not an exhaustive exec
trace of short-lived launcher/helper processes. The command-action logs show a
compile cache hit for every no-op, not a compiler invocation.

[Mix's staleness checks](https://github.com/elixir-lang/elixir/blob/759443e724f55bf58e71c0603644e99058918d52/lib/mix/lib/mix/compilers/elixir.ex#L84-L111)
decide whether to reuse *compiler* state after the project is loaded. They do
not establish that `mix.exs` evaluation uses only the manifest, lock and config.
The rules_elixir examples above use a declared source and toolchain closure,
not a cache of arbitrary live project code. Struo's native read can observe
undeclared workspace paths, and its separate projected read is how it detects
that difference. Caching both by the commonly declared files would hide it.

### Direct tool-probe timings

[`probe-phase-profile/`](probe-phase-profile/) is an instrumented diagnostic,
not a speedup trial. It builds release Struo at
[`e13a5056`](https://github.com/tuist/struo/commit/e13a50565b7927116a46c149f0efe1a015b17559)
with a timer immediately around each bounded host command. The temporary
instrumentation logs elapsed microseconds, executable basename and a fixed
operation label after capture, never arguments or environment values. It does
not change the command or its inputs. Five interleaved native/Struo no-ops on
the 8-vCPU arm64 Tuist sandbox provide the following subdivision:

| Pre-action time | Median |
| --- | ---: |
| `elixir --version` | 128 ms |
| `elixirc --version` | 155 ms |
| `mix --version` | 173 ms |
| Elixir evaluation for Mix home and Hex version | 140 ms |
| Total of the four probes per trial | 630 ms |
| Rest of pre-action window per trial | 5 ms |
| Whole pre-action window | 635 ms |

The 682 ms figure above and the 635 ms diagnostic are from different sampling
blocks. The direct profile attributes nearly all of its own pre-action window
to the probes, not the graph executor. No persistent probe-reuse change was
made: the observed executables can be wrappers around a different runtime,
and Mix home and Hex probing depends on more than the launcher contents or
Elixir and OTP version strings. The 55-record archive (22 BEAM checks) has
SHA-256 `0e1fc0de9b21ae9afd4ff461425e07074eb630b7f09e30860a75f35d44d61f0b`.

### Held concurrent root evaluation

[`held-parallel-root/`](held-parallel-root/) compares the same release base
against separate uncached native and projected root producers that can overlap
before a deferred full-result comparison. Nothing was cached or shipped.

| Scenario | Native Mix median / p95 | Before median / p95 | Candidate median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.232 / 0.238 s | 1.416 / 1.493 s | 1.244 / 1.379 s |
| Semantic warm edit | 0.425 / 0.463 s | 1.921 / 2.011 s | 1.753 / 1.864 s |

The candidate won 19 of 20 no-op pairs and all 20 edit pairs. Median paired
savings were 0.170 s and 0.159 s respectively. All 123 BEAM checks passed.
Review found that dropping a staging-only environment variable changes what
executable manifests can observe, and moving native stdout into the bounded
deferred reader rejects some previously accepted whitespace-padded results.
The projected manifest can read the native result from the path in
`STRUO_MIX_EXPECTED_MANIFEST`, not just check for the variable. Keeping the
variable with a placeholder path would still change that behavior. OTP 29.1.1
decoded a 16,777,231-byte stream containing only leading JSON whitespace and
`{"app":"demo"}`; the deferred reader would reject it at 16 MiB. A smaller
comparison payload could address the transport limit but would not remove the
projected evaluation's data dependency. No output limit was raised.
The implementation was removed rather than ship those compatibility changes.
The 328-record archive has SHA-256
`9161845f45b405224988fd2fa5ae67be86d463da951d6159c6e84aaae1a1c8c1`.

### Held concurrent toolchain probes

[`held-parallel-probes/`](held-parallel-probes/) compares release Struo at
[`625e5018`](https://github.com/tuist/struo/commit/625e5018c874aff35f5a55455ad696cdaab110ce)
with that base plus `candidate.patch.gz`, on an 8-vCPU arm64 Tuist sandbox.
These times describe the candidate with serial fallback, not always-parallel
execution: the logs record two four-slot acquisitions across 41 candidate
sessions, including the seed.

| Scenario | Native Mix median / p95 | Before median / p95 | Candidate median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.233 / 0.238 s | 1.405 / 1.471 s | 1.408 / 1.482 s |
| Semantic warm edit | 0.428 / 0.486 s | 1.909 / 1.972 s | 1.928 / 2.075 s |

The candidate lost 10 of 20 no-op pairs and 12 of 20 warm-edit pairs.
All 123 BEAM checks passed. The 328-record archive has SHA-256
`2f0754aa2622a1de5e8fcbbffe29925c7f6b4e840a602b2263a50abe05a42d75`.

The candidate ran the same four checked commands with an optional aggregate
resource reservation and no new persistent cache. The overlap test passed,
but so did the compatibility counterexample in the retained candidate patch:
when a version wrapper prepares the state a later command inspects, serial
execution returned `installed`, while batching returned `unavailable`. Both
commands succeeded in each run. Mix accepts PATH wrappers and cannot assume
their startup effects are independent. The review also traced a race in which
two failing probes for the same executable can attach the later probe's
status and stderr to the earlier failure. Retained outputs outlive the batch
reservation. The candidate was removed; the serial probes remain unchanged.
