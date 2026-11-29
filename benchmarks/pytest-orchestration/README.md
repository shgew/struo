# Local pytest orchestration

This is a synthetic Linux benchmark for one `pytest_test` target. It compares
two source-built Struo executables with the same pinned native pytest. It is
not a comparison with a real project or with a remote cache.

## Reproduce

Build both recorded source revisions with the same toolchain and profile:

```sh
CARGO_PROFILE_BOOTSTRAP_STRIP=debuginfo mise exec -- cargo build --locked --profile bootstrap -p struo-cli --bin struo
```

Copy each executable to a separate path, set up a Python 3.12.3 virtual
environment, and run:

```sh
python -m pip install pytest==8.3.5 iniconfig==2.1.0 packaging==25.0 pluggy==1.5.0
python benchmarks/pytest-orchestration/run.py /path/to/before /path/to/after /path/to/new-results \
    --base-revision <base-commit> --candidate-revision <candidate-commit> --pairs 20
```

The harness generates each workload from the same deterministic fixture:
3 or 500 distinct test files, one test per file, one sibling directory per
file which must not be traversed. Each arm gets its own live checkout and
home. Untimed seeds warm both Struo caches and the native checkout. Each
round renames one case and changes its asserted arithmetic, then compares:

- **Edit:** Struo must run pytest and report all current cases.
- **Hit:** Struo can reuse the successful result for the unchanged source.
- **Restore:** Remove the normalized report, native report, and pytest log
  before the timer. Struo must restore all three byte-for-byte without running
  pytest. The unchanged hit must retain the same bytes as the recorded miss.

Native runs `python -m pytest -q` with the same declared files as arguments and
executes the suite in all three cells; pytest does not offer Struo's result hit
or output restoration. Native exit status and pass count are checked. Struo's
own results, action/cache state, and number of pytest subprocesses are checked
for every invocation. The three arms rotate order, and setup, validation,
and session-log removal are outside the wall clock. It is a page-cache-warm
comparison, with local cache only, a 512 MiB Struo memory limit, and the Struo
change tracker disabled. Seeds are not cold-start measurements. The separate
instrumented collection run checks the exact current inventory, rather than
using its elapsed time for the wall-clock comparison.

The untimed cache control explicitly declares `pytest.ini`. It checks that
switching to the changed adapter causes a miss, repeating the same inputs
causes a hit, and editing the declared configuration causes a fresh execution.
This round retains the baseline cache policy. It does not claim that all
configuration files pytest might load are tracked without declaring them.

## Results

Seconds, median / exploratory nearest-rank p95, 20 observations per cell:

| Scenario | Struo before | Struo after | Native pytest rerun | Slower Struo pairs |
| --- | ---: | ---: | ---: | ---: |
| 3 files, edit | 1.013 / 1.235 | 1.000 / 1.422 | 0.093 / 0.120 | 10/20 |
| 3 files, cache hit | 0.882 / 1.079 | 0.893 / 1.125 | 0.096 / 0.119 | 8/20 |
| 3 files, restore | 0.879 / 1.084 | 0.867 / 1.238 | 0.090 / 0.139 | 13/20 |
| 500 files, edit | 1.733 / 1.963 | 1.765 / 2.100 | 0.749 / 0.842 | 10/20 |
| 500 files, cache hit | 0.995 / 1.192 | 1.004 / 1.220 | 0.748 / 0.865 | 11/20 |
| 500 files, restore | 1.061 / 1.227 | 0.996 / 1.260 | 0.704 / 0.831 | 10/20 |

The instrumented 500-file collection had identical inventory bytes. Time
attributed to the adapter's ignore hook fell from 101 ms to 9 ms, and about
377,000 generator calls disappeared. In the uninstrumented edit samples, the
wide pytest action median fell from 723 ms to 707 ms. **Whole-command speedup
is not consistent, and native parity was not reached.** Every candidate CLI
p95 was slower than before in this run. Native executes the suite even in
the hit and restore rows; these are not equivalent cache operations.

All 360 timed commands and six seeds succeeded. The cache control verified
miss, upgrade miss, unchanged hit, and declared config edit miss. The paired
timings use the source-built bootstrap profile, which optimizes dependencies
but not Struo's own crates. CPU affinity is in `results/meta.json`. Other local
checks and rejected-candidate trials ran on disjoint affinity sets during
parts of the run. CPU time and I/O were not exclusively allocated.

`results/samples.jsonl` retains every observation, and `results/raw.tar.gz`
retains session traces, native output, reports, the profiles and inventories,
and untimed invalidation evidence. The archive was compared to the original
tree. The exact measured product diff is in `results/candidate.patch.gz`.
The benchmark kept the original before/after source pins when the product
commit was rebased over unrelated main updates.

## Why not replace pytest collection?

- [pytest 8.3.5 collection](https://github.com/pytest-dev/pytest/blob/b55ab2aabb68c0ce94c3903139b062d0c2790152/src/_pytest/main.py#L391-L428) consults configuration, the conftest chain and ignores before descending into directories. Its directory collector deliberately treats initial explicit paths differently. Passing only the exact requested files or node IDs directly to execution would not preserve all these rules.
- [pytest's cache provider](https://github.com/pytest-dev/pytest/blob/b55ab2aabb68c0ce94c3903139b062d0c2790152/src/_pytest/cacheprovider.py) stores values such as last failures and node IDs. Those are not a complete inventory or reusable successful action. Explicit options such as `--lf` change the work and are not used here.
- [Bazel rules_python 1.7.0](https://github.com/bazel-contrib/rules_python/blob/d3ea893113375b0c0f788c3315d8a8f488d69af6/python/private/py_test_rule.bzl#L24-L31) builds an executable test with declared runtime and runfiles. [Buck2's Python prelude](https://github.com/facebook/buck2/blob/0f967e6b3c0086d8fcfc9a7da2589bc4380d2428/prelude/python/python_test.bzl#L30-L74) generates a manifest of explicit modules for its unittest-based test executable. Neither justifies bypassing pytest's collection hooks or persisting a version probe of an arbitrary host interpreter without a complete runtime input contract.

## Diagnostics not used for the primary comparison

`results/diagnostics/` retains the unoptimized CLI trials, the ancestor-set
candidate, the first bounded candidate, and attempted default-config fixes.
These varied in build profile, CPU affinity or concurrent activity, and in
whether the validation passed. Do not pool them with the final pairs.

The published baseline reused stale results after an undeclared package-root
`pytest.ini` edit despite listing a schema default. The negative Shellspec and
raw outputs are retained. Walking for default literals was rejected because it
can touch unrelated trees; direct path detection alone did not track a linked
destination edit; the resolved-destination variants would regress valid
config aliases with a final non-UTF-8 name. None of those default-config
changes are part of this round. Declare configuration and runtime data
explicitly. Portable treatment of arbitrary config aliases remains separate
work.

One instrumented warm hit in `results/validation/` shows four independent
Python version/import probe pairs, even though the test subprocess does not
run. A separate bootstrap session showed substantial work both before action
analysis and between a completed cache restore and result publication.
These observations motivate profiling shared test metadata and discovery after
the incoming runtime changes; they are not a quantified cause of all the
wall-clock gap. Never reuse pre-run observations as post-run validation.

## Path manifest diagnostics

The next candidate passes declared source and coverage paths through a
generated action input instead of repeating them on the Python command line.
It gives pytest the paths in the original order and leaves its native
collection, filtering, and configuration hooks in place. The adapter treats
option-like declared paths as literal paths.

[`results/path-manifest/`](results/path-manifest/) retains two bootstrap
comparisons and their exact candidate patches. Neither is a release-speed
comparison. The 500-file run measured the first draft; the 2,500-file run
measured the reviewed version over the same published `04f309f4` base. Each
used 20 rotating pairs per cell; the runs overlapped later in the 500-file
trial, and the 2,500-file run overlapped a release build on a different CPU
affinity set. Keep those runs separate from release measurements.

The 2,500-file collection profile had identical inventory bytes. Adapter
argument parsing fell from 102 ms to 1 ms in the instrumented runs. In the
bootstrap 2,500-file edit cell, the wall median fell from 5.421 s to 5.275 s,
while exploratory p95 rose from 6.082 s to 6.376 s. At three files the reviewed
candidate was slower by median in each cell. The JSON summaries retain all
cells, native timings, p95s, and slower pair counts.

The validation archive records the baseline exceeding the simulated argv
limit, the candidate running all 176 tests under that limit, deferred
per-test coverage, and a manifest producer cache hit feeding an edited suite
that had to run again after its outputs were removed. The simulated argv
limit is not a native Windows run.

## Path manifest release comparison

The optimized pair used published baseline `3944091b345d977f61d31f628f0a245d58c8977b`
and local candidate `35882cc520b5f893eb79c6aa2150f60c93e01341`, before rebasing the
candidate onto newer main. Build each with
`CARGO_PROFILE_RELEASE_STRIP=debuginfo mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 4`.
Use the reproduction command above with `--wide-files 2500 --pairs 20` and
`--build-profile 'release (thin LTO, codegen-units=1, strip=debuginfo)'`.
Run the pair after the builds and validation have finished. Seconds below are
median / exploratory nearest-rank p95, with 20 observations per cell.

| Scenario | Struo baseline | Struo candidate | Native pytest rerun | Candidate slower pairs |
| --- | ---: | ---: | ---: | ---: |
| 3 files, edit | 0.925 / 1.087 | 0.957 / 1.060 | 0.096 / 0.121 | 9/20 |
| 3 files, hit | 0.831 / 0.972 | 0.851 / 1.021 | 0.094 / 0.110 | 10/20 |
| 3 files, restore | 0.819 / 0.961 | 0.835 / 0.996 | 0.095 / 0.107 | 10/20 |
| 2,500 files, edit | 4.491 / 4.770 | 4.411 / 4.838 | 4.256 / 4.718 | 8/20 |
| 2,500 files, hit | 1.192 / 1.384 | 1.197 / 1.362 | 4.329 / 4.599 | 7/20 |
| 2,500 files, restore | 1.193 / 1.428 | 1.214 / 1.368 | 4.337 / 4.680 | 11/20 |

The wide edit improved by 80 ms by ratio of medians (about 1.8%), but its
p95 worsened and native remained faster. Wide hits and restores were already
faster than native reruns. Native parity was not reached for edited suites
or for any three-file cell. All 360 timed commands passed their controls;
collection inventories matched byte for byte. The optimized candidate also
passed 11 focused CLI examples. See the [release evidence](results/path-manifest/release/)
for binary checksums, profiles, raw output, samples, paired ratios, and
invalidation checks. A separately traced hit on the optimized shared baseline
still launched four Python-version and four pytest-version subprocesses but
no test runner. That diagnostic is not part of the timed population.

### Rejected version probe shortcut

Run `python benchmarks/pytest-orchestration/probe_versions.py` in the pinned
environment to compare 20 subprocess observations per probe. The [raw probe
diagnostic](results/version-probes.json) records 84.3 ms median for importing
pytest, 37.4 ms for reading the installed distribution metadata, and 0.9 ms
for the Python version banner. This is a subprocess diagnostic, not an
end-to-end comparison. Distribution metadata misses an imported shadow
module's version and succeeds when the actual import fails. Do not use it as
the discovery or action identity, and do not persist the actual import under
an incomplete set of interpreter inputs.

The four imports belong to separate analysis scopes. Sharing compiled
Starlark alone should not remove them. The two post-run metadata consumers
are candidates for sharing work within the post-run phase, but must not
reuse pre-run host observations to authorize an inventory binding.

## Published prelude reuse

The same release harness isolates published commit `3c4f19f5b0def812ce7385141ed6cd619e3b1561`
against its exact parent, `568ba9ab00f44850843102764e04e85c63143a0e`.
Use the release build and harness commands above with `--upgrade-cache hit`:
only compiled Starlark and its metadata changed, so the existing result must
remain reusable. Seconds are median / exploratory nearest-rank p95, with
20 observations per cell.

| Scenario | Before | Prelude reuse | Native pytest rerun | Slower pairs |
| --- | ---: | ---: | ---: | ---: |
| 3 files, edit | 0.847 / 0.974 | 0.533 / 0.612 | 0.083 / 0.098 | 0/20 |
| 3 files, hit | 0.767 / 0.837 | 0.451 / 0.499 | 0.083 / 0.097 | 0/20 |
| 3 files, restore | 0.751 / 0.847 | 0.444 / 0.495 | 0.084 / 0.097 | 0/20 |
| 2,500 files, edit | 4.216 / 4.953 | 3.906 / 4.357 | 4.065 / 4.535 | 1/20 |
| 2,500 files, hit | 1.203 / 1.395 | 0.875 / 1.061 | 4.116 / 4.748 | 0/20 |
| 2,500 files, restore | 1.152 / 1.373 | 0.900 / 1.057 | 4.202 / 4.755 | 0/20 |

The candidate came in below native in the wide edit median and exploratory
p95, but all three small cells still lagged native. A native rerun is not a
cache hit or restore. All 360 timed commands passed their controls, and
collection inventories matched byte for byte. The upgrade and repeat reused
the exact artifacts, and a declared config edit reran pytest. Separate tests
on both revisions changed or broke the host import during execution; neither
variant published a discovery binding. See the [raw prelude reuse evidence](results/prelude-reuse/).

## Rejected integration timing: discovery admission regression

The release pair from `3c4f19f5b0def812ce7385141ed6cd619e3b1561` to
`667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` used the same 512 MiB limit,
2,500-file wide case and 20 rotating pairs. All 360 timed commands returned
the correct test results and cache dispositions. The candidate still failed
the stable discovery control: it omitted the discovery fingerprint, runner
and file sharding from the unchanged manifest. The session trace reported an
unavailable 128 MiB snapshot reservation. The hit trace ran only one pytest
version check instead of four. This is reduced work, not an equivalent speedup.

Seconds, median / exploratory nearest-rank p95:

| Scenario | Before | Integrated fallback | Native pytest rerun | Slower pairs |
| --- | ---: | ---: | ---: | ---: |
| 3 files, edit | 0.475 / 0.479 | 0.225 / 0.229 | 0.077 / 0.079 | 0/20 |
| 3 files, hit | 0.395 / 0.401 | 0.146 / 0.147 | 0.076 / 0.077 | 0/20 |
| 3 files, restore | 0.396 / 0.405 | 0.146 / 0.146 | 0.077 / 0.077 | 0/20 |
| 2,500 files, edit | 3.644 / 4.277 | 3.592 / 4.302 | 3.870 / 4.489 | 6/20 |
| 2,500 files, hit | 0.817 / 1.014 | 0.784 / 0.993 | 3.863 / 4.749 | 3/20 |
| 2,500 files, restore | 0.812 / 1.006 | 0.796 / 1.006 | 3.838 / 4.908 | 4/20 |

The [raw regression evidence](results/integrated-admission-regression/)
includes both arms, the losing pairs, the direct hit trace and the failed
portable-inventory control. The harness's standalone adapter collection
inventories were byte-identical; that check does not cover persistence of
the CLI's portable manifest. An optimized verification build and control
commands overlapped later wide samples on a separate CPU affinity set.

## Rejected collect-only adapter trial

This trial removed unused execution-report records from collect-only runs
and unused inventory records from ordinary execution. It was measured at
the Python subprocess boundary, not as an end-to-end Struo release benchmark.
The baseline adapter was extracted from `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d`;
the exact prototype is retained with the results. Python 3.12.3 and pytest
8.3.5 ran on affinity slots 0–7. Each arm collected the same exact IDs in
20 rotating pairs after an untimed seed. Test bodies would fail if executed.

| Collected cases | Before median / p95 | Prototype median / p95 | Native median / p95 | Slower pairs |
| --- | ---: | ---: | ---: | ---: |
| 25 | 74.393 / 76.609 ms | 74.308 / 76.187 ms | 72.092 / 78.167 ms | 9/20 |
| 15,000 | 393.509 / 416.807 ms | 383.872 / 398.817 ms | 373.520 / 384.138 ms | 2/20 |

The native arm writes no Struo inventory. Both adapter arms preserved exact
collection and passed the extracted pytest compatibility controls. The
wide-stage median gain was under 10 ms, and the new adapter bytes would
invalidate existing successful test-action cache entries on upgrade. The
prototype was not shipped or taken to a whole-command release comparison.
See [reproduction, samples, and candidate patch](results/collect-only-ablation/).

## Rejected post-run metadata deduplication

A traced warm hit with valid discovery launched four `import pytest` version
probes and did not execute the pytest suite. We tried sharing the fresh
post-run metadata between manifest construction and fingerprint validation.
Review found that an equal target definition did not guarantee equivalent
resolution inputs or establish that the target was directly authored. The
prototype was rejected without weakening discovery checks. See the
[trace, red test, and rejected patch](results/post-metadata-rejected/).

## Published startup changes with bound discovery

The optimized release comparison pins `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d`
and `1acf1903a3bf8775c3a5dcf4903a24586e94e6af`. The range includes the
embedded export index and selective resolver loading, but does not isolate
either change. Run the release reproduction with `--wide-files 2500 --pairs 20
--upgrade-cache hit --require-bound-manifest`. The last flag removes any
prior manifest before timing and requires every Struo invocation to publish
a new discovery binding, pytest runner, file sharding and the exact expected
case IDs. Python and pytest versions are unchanged from the earlier trials.

Seconds, median / exploratory nearest-rank p95:

| Scenario | Before | After | Native pytest rerun | After slower pairs |
| --- | ---: | ---: | ---: | ---: |
| 3 files, edit | 0.670 / 0.734 | 0.696 / 0.740 | 0.078 / 0.093 | 12/20 |
| 3 files, hit | 0.590 / 0.642 | 0.587 / 0.642 | 0.079 / 0.091 | 11/20 |
| 3 files, restore | 0.617 / 0.645 | 0.595 / 0.644 | 0.079 / 0.091 | 11/20 |
| 2,500 files, edit | 4.857 / 5.121 | 4.812 / 5.018 | 3.952 / 4.141 | 7/20 |
| 2,500 files, hit | 1.983 / 2.057 | 1.957 / 2.127 | 3.947 / 4.068 | 6/20 |
| 2,500 files, restore | 1.932 / 2.047 | 1.955 / 2.106 | 3.951 / 4.081 | 10/20 |

All 360 timed commands and six seeds passed. The adapter collection
inventories matched byte for byte. The upgrade and repeat retained exact
artifacts; editing the declared config reran pytest. Small edits and wide
restores were slower by median, and the wide hit p95 was slower despite a
lower median. Neither edited suite reached native parity. Native reruns the
suite even in the hit and restore rows.

The bound-manifest gate rejected `667fb3c5` at seed. All 11 focused pytest
Shellspec examples passed on `1acf1903`, including host import invalidation,
relocated batch replay and deferred coverage. A separate, untimed warm-hit
trace on `1acf1903` still shows four pytest import probes and no suite
execution. See the [raw samples, manifests, and controls](results/published-startup/).

## Literal marker lookup

Bypassing wildcard expansion for simple literals while keeping the same path
lookup improved wide edit, hit, and restore times by 0.8%, 2.1%, and 1.7% by
paired median. Small medians were effectively flat, small edit and restore
exploratory p95 worsened, and edits still trailed native. See [release pins,
all 360 samples, and the comparison against native pytest](results/literal-markers/).

## Scoped test metadata

The [pinned release-profile comparison](results/scoped-metadata/) isolates the
generic scoped metadata engine. Paired median times fell 39–45% for three
files and 6–15% for 2,500 files. Wide cache hits and restores beat a native
rerun; edited suites and all three small scenarios still trailed native.
The retained run includes all 360 samples, one losing wide edit pair, the
portable manifest and cache checks, and 13 passing focused Shellspec examples.
