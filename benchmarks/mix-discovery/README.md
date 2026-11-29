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
