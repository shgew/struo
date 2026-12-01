# Ruby orchestration diagnostics

This is a local Struo development comparison, not a release benchmark or a
Head Start project. Both executables are Linux debug builds from the same
Struo baseline and Rust toolchain. The before source is the pushed
`1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`; apply the retained Ruby patch
to that revision to reconstruct the after product source. Both builds run
the same Ruby installation and gems. See `results/meta.json` for exact
versions and binary checksums.

## Method

- The small RSpec and Minitest workspaces come from the pinned Struo starters.
  A seed runs each through the respective Struo CLI and checks that both units
  passed. Each variant and runner has its own workspace; each variant has its
  own XDG cache and state. The change tracker is off, and caching is local.
- The plan cases time warm explicit plan export through the full CLI. We check
  batch and target equivalence. We retain rather than equate the binding
  fingerprints, since the changed prelude participates in the fingerprint.
  Native RSpec and Minitest do not export Struo plans.
- The inventory case times the materialized adapter directly with a generated
  10,000-example suite and the real RSpec dry-run. Each example body raises if
  executed. We compare every sorted unit ID to the expected IDs. The direct
  native control runs the same RSpec dry-run and JSON formatter but does not
  pay Struo startup, JSON normalization or inventory writing. Comparing its
  example IDs happens outside the timer.
- Each scenario has 20 before/after pairs, alternating order, with the native
  control rotating through positions in the inventory scenario. No compilation
  runs during timing. Seeds are untimed for comparison purposes. The p95 is
  nearest rank and exploratory, not an equivalence claim. GNU time reports the
  largest RSS of the command or its children, not their combined memory.

To reproduce with the same Ruby and gems installed, build both binaries
using `mise exec -- cargo build --locked -p struo-cli --bin struo`, then run:

```sh
mise exec -- python3 benchmarks/ruby-orchestration/run.py /path/to/before /path/to/after /path/to/new-results
```

## Results

Seconds, median / exploratory p95; 20 observations per cell:

| Scenario | Before | After | Native |
| --- | ---: | ---: | ---: |
| RSpec dry-run and inventory | 0.465 / 0.566 | **0.415 / 0.515** | 0.390 / 0.415 |
| RSpec plan export | 4.548 / 4.826 | 4.522 / 4.876 | Not applicable |
| Minitest plan export | 4.324 / 4.623 | 4.297 / 4.525 | Not applicable |

Inventory median decreased 10.8%, but the adapter still took 6.4% longer
than bare RSpec at the median, and about 24% longer at p95. The adapter
produces an additional normalized inventory; the native control writes only
RSpec JSON. No native parity is established. RSpec plan p95 regressed 1.0%,
and the small plan median differences do not establish a meaningful speedup.
Median maximum RSS for inventory was 64,100 KiB before, 65,948 KiB after and
64,044 KiB native; this probe does not establish lower overall memory usage.

`results/samples.json` keeps all 140 timings in measured order.
`results/raw.tar.gz` contains every command's stdout, stderr and RSS, both
first-round inventories and all four seed test reports. The archive was
extracted and compared byte-for-byte with the raw directory. The two retained
baseline `strace` profiles are separate from the timed runs. They show two
invocations of each relevant version probe during full plan export. Within one
lowering, the host already memoized identical probes; deduplicating the Starlark
calls does not eliminate subprocesses across analysis sessions.

## Native source references

- RSpec Core 3.13.7's `exe/rspec` invokes `RSpec::Core::Runner`. Its `runner.rb`
  configures the runner, loads spec files and announces filters before
  dispatching ordered example groups through the reporter. Keeping the native
  dry-run preserves configuration, load-time behavior and example identity.
  A source-only file scan cannot replace it.
- Minitest 6.0.0's `lib/minitest.rb` installs an `at_exit` handler which runs
  the registered suites with that process's `ARGV`. Loading several test files
  into one interpreter changes process isolation and can change results, so
  Struo still runs one interpreter per selected file.
- Bazel's [`rb_test`](https://github.com/bazel-contrib/rules_ruby/blob/81a3c0abd2da6dd7ca8bc5c676aa138ea4ea4955/ruby/private/test.bzl)
  uses the `rb_binary_impl` rule and
  [execs the declared entrypoint](https://github.com/bazel-contrib/rules_ruby/blob/81a3c0abd2da6dd7ca8bc5c676aa138ea4ea4955/ruby/private/binary/binary.sh.tpl#L100)
  through the configured toolchain (and Bundler when declared). It does not
  reinterpret RSpec or Minitest semantics. The public Buck2 prelude does not
  list a Ruby rule family for comparison.

## Compact RSpec formatter

The second round pairs debug binaries from pushed baseline
`04f309f4836a599325cc924bf2b306d97687a413`, with only the retained Ruby patch
applied to the candidate. It reruns the same generated suite, not the two
unchanged plan workloads. The untimed seed exercises the actual Struo target
with both `compact_inventory` and `coverage_per_test` enabled; timed samples
invoke the emitted adapter and formatter directly. The standard RSpec formatter
still runs in the native control, and it remains the default in Struo.

```sh
mise exec -- python3 benchmarks/ruby-orchestration/run.py /path/to/before /path/to/after /path/to/new-results \
  --base 04f309f4836a599325cc924bf2b306d97687a413 --compact
```

The first compact comparison used Python's timed `subprocess.run` wait,
which polls and quantizes short observations. The corrected harness delegates
the deadline to GNU `timeout` and waits synchronously. The exploratory run is
retained but is not used for the measured result. Pre-review and partially
reviewed diagnostics are also retained separately from the final samples.

| 10,000 examples, 20 observations | Median | Exploratory p95 | Median peak RSS |
| --- | ---: | ---: | ---: |
| Previous Struo JSON inventory | 0.314 s | 0.325 s | 64,034 KiB |
| Struo compact inventory | 0.297 s | 0.307 s | 61,792 KiB |
| Native RSpec JSON dry run | 0.270 s | 0.352 s | 63,998 KiB |

Compact inventory improved the before median by 5.2%, but remained 10.2%
slower than bare RSpec at the median. The measured p95 was lower than bare
RSpec in this run; the earlier corrected runs had a higher candidate p95, so
this does not establish stable tail parity. All 60 timed inventories matched
the expected native IDs; every generated body would have failed if executed.
See `compact/results/` for the pins, candidate patch, all samples, archived
raw outputs, diagnostic runs, and verification logs.

A separate 20-pair process-only control removed the parent adapter from the
timed command. The compact formatter alone took 0.255 s median / 0.259 s
exploratory p95 versus 0.267 / 0.271 s for standard JSON. Both returned the
same 10,000 native IDs; neither command wrote Struo's normalized inventory.
The process trace shows a separate Ruby interpreter before RSpec and a short
post-run validation phase. This identifies a candidate for further work, not
end-to-end native parity. The two traces and all process-only timings are in
`compact/results/process-profile.tar.gz`.

### Optimized rerun on the shared baseline

Both Struo executables were rebuilt with the pinned `cargo build --release
--locked -p struo-cli --bin struo` profile, before and after the compact Ruby
patch on `3944091b345d977f61d31f628f0a245d58c8977b`. Use `--compact
--include-plans` and that baseline with the same harness. The normal RSpec
seed is rerun after the opt-in coverage seed so both plans measure the same
retained manifest. The formatter is copied out of the output directory before
that normal seed replaces it. Two rejected harness attempts are retained.

| Scenario, 20 observations | Before median / p95 | After median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| RSpec inventory | 0.389 / 0.455 s | 0.375 / 0.423 s | 0.350 / 0.409 s |
| RSpec plan export | 0.719 / 0.810 s | 0.708 / 0.776 s | Not applicable |
| Minitest plan export | 0.496 / 0.583 s | 0.505 / 0.589 s | Not applicable |

The optimized compact path is 3.6% faster than the previous adapter and
7.0% slower than bare native RSpec at the median. Its timing starts at the
Ruby adapter, so Rust optimization affects artifact preparation outside that
timer, not the formatter or subprocess runtime. The optimized plan exports
are much faster than the historical debug samples; the different baseline
and harness do not isolate the effect of optimization. The Minitest median
increased 1.8% in this run, despite unchanged Minitest execution behavior.
Full paired samples and raw evidence are under `compact/release/`.

### Lean compact discovery adapter

Both Struo arms opt in to the same compact formatter. The candidate uses a
discovery-only adapter and streams each of the configured runner's output
pipes instead of buffering full logs. It still waits for the runner and both
pipes before validating IDs and writing the normalized inventory. The
untimed CLI seeds verify standard execution and per-example coverage with
compact discovery, including a leading separator in the configured arguments.

Build each binary with `mise exec -- cargo build --release --locked -p
struo-cli --bin struo`, then pair them with:

```sh
mise exec -- python3 benchmarks/ruby-orchestration/run.py /path/to/before /path/to/after /path/to/new-results \
  --base 5452b869 --lean-inventory --include-plans
```

`lean/pre-shared/` retains an exploratory run on `e84417df` before the
shared prelude reuse change and before the final review fixes. Inventory
improved from 0.362 / 0.382 s to 0.349 / 0.372 s (median / p95); native was
0.331 / 0.363 s. RSpec plan export was slower at both quantiles and Minitest
plan p95 was slower. These samples do not establish parity or characterize
the final candidate.

The reviewed candidate was rejected on `5452b869`, which includes immutable
prelude reuse. The release before and after builds differ only by the retained
candidate patch. Each tested RSpec arm selected the same 10,000 IDs.

| Scenario, 20 observations | Before median / p95 | Candidate median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| RSpec inventory | 0.322 / 0.364 s | 0.332 / 0.395 s | 0.300 / 0.345 s |
| RSpec plan export | 0.353 / 0.442 s | 0.359 / 0.426 s | Not applicable |
| Minitest plan export | 0.170 / 0.201 s | 0.174 / 0.215 s | Not applicable |

Inventory was 3.2% slower at the median and 8.6% slower at exploratory p95
than the existing compact adapter. The current Struo baseline remained 7.1%
behind bare native RSpec at the median. The plan baseline dropped from
0.690 to 0.353 s for RSpec and from 0.492 to 0.170 s for Minitest across the
two revisions; this is not an isolated measurement of prelude reuse. Both
runs retain all 140 timed arms, including losses. See `lean/shared/` for the
reviewed patch, pinned binaries and tool versions, samples, validation logs,
and raw outputs.

### Direct runner and deferred normalization trial

The release baseline at `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` includes
both the combined resolver and immutable prelude reuse. Running `run.py`
with the same baseline binary in both slots and `--compact --include-plans`
compares Struo's standard and compact profiles on identical example IDs.
Across 20 runs per arm, the 10,000-example inventory took 343 / 390 ms with
standard Struo JSON, 320 / 364 ms with compact Struo JSON, and 293 / 337 ms
with bare native RSpec (median / exploratory p95). The compact median was
9.5% behind native. See `direct/baseline/` for all observations.

The rejected candidate invoked the configured runner directly and validated
its compact report in a deferred Starlark action. With both binaries built
in release mode, `direct.py BEFORE AFTER RESULTS --base 667fb3c5` measured
the full two-example coverage workflow. The 20 paired runs took 1,200 /
1,231 ms before and 1,174 / 1,192 ms with the candidate. The native control
took 70 / 75 ms, but only performs discovery, not two coverage executions
and result merging. This trial does not establish standalone inventory
parity or compare equivalent native coverage workflows.

The end-to-end fixture failed on the pinned baseline and passed with the
candidate. Review blocked shipment: deferred expansion can reopen a report
replaced by a concurrent invocation after the producer releases its output
lock. A replacement report could have come from a failed invocation. The
prototype also needs a regular-file check before capture and a typed, bounded
read of the successful producer's artifact. The existing adapter remains
unchanged. See `direct/direct/` for timings and raw output and `direct/trial/`
for the candidate patch and validation logs.

### After the shared startup improvements

Rebuilt `1acf1903a3bf8775c3a5dcf4903a24586e94e6af` with `mise exec --
cargo build --release --locked -p struo-cli --bin struo -j 8`. This pin
includes the built-in export index and selective resolver loading. Run
`run.py` with that same binary in both slots, `--base 1acf1903 --compact
--include-plans`, to compare the shipped standard and compact profiles.

| Scenario, 20 observations | Standard median / p95 | Compact median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| RSpec inventory | 304 / 335 ms | 286 / 314 ms | 266 / 313 ms |
| RSpec plan export | 462 / 479 ms | 460 / 482 ms | Not applicable |
| Minitest plan export | 271 / 295 ms | 273 / 298 ms | Not applicable |

The timed inventory arms select the same 10,000 examples. Struo starts
at the Ruby adapter and additionally writes a normalized inventory. Native
RSpec writes its own JSON only. Compact discovery still trails native by
7.4% at the median. Both plan arms use the same binary and configuration;
their spread is a control, not an effect of the compact formatter. This
run does not isolate the two startup changes from other differences
between revisions.

Separate `strace -f -ttt -T -e trace=execve,wait4` runs found three
`ruby --version` probes in each plan export and three `rspec --version`
probes in the RSpec export. The standard inventory trace also shows an
extra Ruby interpreter before the configured runner starts. Traces are
diagnostic only and excluded from the timings. All samples, raw outputs,
and the traces are in `startup/1acf1903/`.

### After the Linux host-command wait change

Rebuilt `d03b6cc53e5a4b1c0cf15f90bd2d5839017446fa`, which includes
`7cdfaf96`, using the same release command. Run `run.py` with that binary
in both slots and `--base d03b6cc5 --compact --include-plans`.

| Scenario, 20 observations | Standard median / p95 | Compact median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| RSpec inventory | 368 / 419 ms | 350 / 407 ms | 314 / 393 ms |
| RSpec plan export | 485 / 555 ms | 478 / 532 ms | Not applicable |
| Minitest plan export | 273 / 317 ms | 283 / 317 ms | Not applicable |

All three inventory arms again selected the same 10,000 IDs. Compact
was 11.7% slower than native at the median in this run. Inventory timing
starts at the Ruby adapter and does not exercise the Rust host-command
wait path. The plan arms do exercise it but are identical controls; this
run does not isolate that change. Raw evidence is in `startup/d03b6cc5/`.

### After scoped test metadata loading

Built `203bb505ea0c394a6620692d34754ccf456c628a` in release mode, including
`ec5e235e`. Run `warm.py BINARY RESULTS --base 203bb505` for the full CLI
comparison. For the adapter and plan controls, run `run.py` with that same
binary in both slots, `--base 203bb505 --compact --include-plans`.

| Scenario, 20 observations | Struo median / p95 | Native median / p95 |
| --- | ---: | ---: |
| Full RSpec, two passing examples | 315 / 322 ms | 77 / 83 ms |
| Full Minitest, two passing files | 55 / 59 ms | 82 / 87 ms |
| Standard RSpec adapter discovery, 10,000 IDs | 331 / 373 ms | 291 / 332 ms |
| Compact RSpec adapter discovery, 10,000 IDs | 315 / 355 ms | 291 / 332 ms |

Every timed full CLI Struo run is a verified local cache hit. Native RSpec
executes both examples and writes its native JSON; native Minitest executes
each file in its own Ruby process. Both native arms rerun tests on every
sample. Minitest's win is for cache hits on these two files, not cold
execution or discovery. Compact discovery still trails native by 8.4% at
the median; that timer excludes CLI startup. Plan export medians were
212–213 ms for RSpec and about 37 ms for Minitest, with no native plan
equivalent. No prior binary was timed alongside this run, so changes from
earlier results do not isolate `ec5e235e`. The samples and raw outputs are
in `startup/203bb505/`.

### Rejected probe-free manifest projection

The trial skips Ruby and RSpec version commands when projecting normalized
results into the post-run manifest. Test execution analysis and the independent
before-run and after-run discovery fingerprint calls still probe the configured
tools. On warm cache hits, this removes one version invocation per tool.

That change is unsafe. RSpec evaluates `.rspec` ERB before printing its version.
The counterexample changes a sibling file after the third version invocation
has printed its old output. The executable, options file, normalized test units,
and test action cache hit are unchanged. The pinned baseline observes the new
output on the fourth invocation and withholds the discovery binding. The
candidate binds the old discovery fingerprint. Review also found that a runner
can change the normalized report during the now-later probe and that a custom
projection can advertise filtering or sharding that was never fingerprinted.
The production projection was not shipped; the regression remains in Shellspec.

The optimized baseline is `203bb505ea0c394a6620692d34754ccf456c628a`.
Decompress and apply `projection/00d17fce/candidate.patch.gz` to
`00d17fce1844b1b782dd42802d9c770e21e1e8cc` to reconstruct the isolated candidate;
the commits differ only in benchmark evidence before applying that patch.
Build both with `mise exec -- cargo build --release --locked -p struo-cli
--bin struo -j 8`. Run the three-arm comparison on a Linux AMD EPYC orb with
the tools and binary checksums recorded in `projection/00d17fce/meta.json`:

```sh
mise exec -- python3 -B benchmarks/ruby-orchestration/warm.py \
  /path/to/baseline /path/to/new-results --candidate /path/to/candidate --base 00d17fce
```

Both Struo arms use independent workspaces, local caches, and the default
memory budget. The warm harness checks cache hits, exact native and normalized
unit IDs, outcomes, and agreement of the stable manifests apart from their IDs
and build-specific fingerprints. Native reruns both units on every sample.
Order rotates through all six permutations. The counterexample runs separately
and does not contribute to timings.

| Full warm CLI, 20 observations per arm | Baseline median / p95 | Rejected median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| RSpec, two examples | 277 / 297 ms | 216 / 238 ms | 68 / 73 ms |
| Minitest, two files | 48 / 52 ms | 47 / 51 ms | 75 / 86 ms |

The p95 is exploratory nearest rank. The median of paired candidate/baseline
ratios was 0.79 for RSpec and 0.96 for Minitest. RSpec still took more than
three times the native median despite hitting the cache. The small Minitest
delta does not establish a material improvement. The trial does not measure
cold execution, plan export, or large-suite discovery.

`projection/00d17fce/` retains the build pins and checksums, all 120 timed
observations in execution order, archived stdout, stderr, resource samples,
and reports, plus the baseline and candidate Shellspec logs. The baseline
passed the mutation control; the isolated release candidate failed only the
assertion that the changed run must not bind discovery.

### Warm baseline after the shared glob changes

This pairs two pushed revisions, `203bb505ea0c394a6620692d34754ccf456c628a`
and `d9fadb99fd04a68c234c87d8a3975cc7a93839f6`. Both use unchanged Ruby
rules and starter fixtures, and neither includes the artifact handoff draft.
Build each with `mise exec -- cargo build --release --locked -p struo-cli
--bin struo -j 8`, then run `warm.py` with the older binary first,
the newer binary as `--candidate`, and `--base d9fadb99`. These pins differ
in shared code, so the comparison does not isolate the glob changes.

| Full warm CLI, 20 observations per arm | Older pin median / p95 | Newer pin median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| RSpec, two examples | 270.8 / 280.0 ms | 270.8 / 278.3 ms | 67.5 / 74.1 ms |
| Minitest, two files | 48.3 / 51.3 ms | 46.9 / 50.8 ms | 72.6 / 77.2 ms |

The p95 is exploratory nearest rank. The harness checked passing results
for 120 timed runs, exact IDs for both Struo arms and native RSpec, and two
passing file runs for native Minitest. Both Struo arms hit their caches
and produced matching stable manifests. Native runs the tests on every sample;
the Minitest result applies only to a Struo cache hit on these two files.
The RSpec median was unchanged and remains about four times native.

Separate process traces on the newer pin show four `ruby --version` probes
for each runner and four additional `rspec --version` probes for RSpec.
This confirms the startup cost persists; it does not make the probes safe
to merge. Direct deferred normalization also remains out of production:
the planner needs a bounded read of a verified regular-file artifact tied
to the successful producer, not a workspace report another invocation can
replace. The three targeted Shellspec examples passed: RSpec and Minitest
batching and the RSpec version-probe mutation control.

`startup/d9fadb99/` retains metadata, all paired samples and raw outputs,
the separate traces and the Shellspec log from the AMD EPYC Linux orb.
