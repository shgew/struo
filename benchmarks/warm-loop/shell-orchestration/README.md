# Shell orchestration diagnostics

Linux orb, Rust 1.99.0, ShellSpec 0.28.1, local cache, tracker disabled.
Both binaries used `CARGO_PROFILE_RELEASE_LTO=false` and
`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` with `cargo build --locked --release
-p struo-cli`. See each run's metadata for revisions and executable checksums.
These are candidate measurements, not release or native-parity claims.

`../shell-orchestration.py` generates the fixtures, seeds each mode in an
independent workspace with its own home, and alternates the two Struo binaries
for 20 pairs per scenario, interleaving the direct native controls. Each edit
changes observed behavior. The measured interval includes CLI/process startup,
but not edits, assertions or seed runs. The script fixture declares 900 files
and reads one at runtime: direct shell does not implement that cache-input
contract. ShellSpec directly runs one example and does not emit Struo's
normalized report. Traced runs are kept separately from the timing samples.

Run the Python harness with `--before <binary> --after <binary> --before-rev
<source> --after-rev <source> --shellspec <0.28.1 executable> --output <new
directory> --trace`. Raw rows are retained as `samples.jsonl.gz`.

In `portable-setup`, medians / exploratory nearest-rank p95, milliseconds:

| Scenario | Before | Candidate | Native |
| --- | ---: | ---: | ---: |
| ShellSpec unchanged | 607.44 / 693.79 | 607.68 / 676.46 | 130.38 / 133.55 |
| ShellSpec changed | 729.08 / 842.40 | 729.82 / 787.74 | 129.65 / 132.45 |
| Annotated script unchanged | 11.54 / 15.36 | 10.90 / 12.77 | 0.68 / 0.86 |
| Annotated script changed | 13.09 / 14.47 | 11.97 / 13.93 | 0.61 / 0.73 |

The annotated-script trace records 10,827 versus 6,322 `readlink` calls.
The ShellSpec correctness change is not a demonstrated median speedup. The
candidate also predates the final symlink staging and non-UTF-8 handling.
`rejected-create-dirs` preserves an earlier experiment that folded portable
directory preparation into the test command. Review rejected that variant
because some remote providers do not support command setup. Its ShellSpec
p95 was worse in both scenarios, and all samples remain in the record.

## Independent annotated-script round

`script-shipping` compares the public `04f309f4` baseline with the independent
script-path change. No ShellSpec changes are present in either binary; those
rows are a control, not a second ShellSpec candidate.

| Scenario | Before | Script change | Native |
| --- | ---: | ---: | ---: |
| Annotated script unchanged | 12.60 / 13.98 | 11.67 / 13.42 | 0.85 / 1.03 |
| Annotated script changed | 12.16 / 15.13 | 11.53 / 12.52 | 0.66 / 0.89 |

The script edit median improves 5.2%, and the unchanged median improves 7.4%.
The native shell still has a substantially lower fixed cost. The unchanged
ShellSpec control's edit samples moved from 684.69 / 724.37 ms to 689.97 /
743.15 ms even without a ShellSpec change; these observations are retained.

## Scoped ShellSpec analysis

`shellspec-scope` compares `a4e3a1a3` with the standalone ShellSpec prelude
change. This round does not change the annotated-script execution path.

| Scenario | Before | Scoped module | Native |
| --- | ---: | ---: | ---: |
| ShellSpec unchanged | 534.17 / 588.10 | 478.03 / 532.52 | 130.99 / 133.37 |
| ShellSpec changed | 708.27 / 761.35 | 651.83 / 698.49 | 132.90 / 135.42 |
| Annotated script unchanged | 10.90 / 12.50 | 11.58 / 13.61 | 0.83 / 0.92 |
| Annotated script changed | 12.69 / 13.78 | 12.79 / 17.97 | 0.72 / 0.86 |

ShellSpec medians fell by about 56 ms in both cases but remain above the
native control. Annotated-script controls were slower in this round, most
visibly in the edited tail. All paired samples and separate traces are retained.

`shellspec-scope-published` repeats the same 20 pairs against the published
shared runtime baseline, `3944091b`. Median / exploratory nearest-rank p95, ms:

| Scenario | Shared baseline | Scoped module | Native |
| --- | ---: | ---: | ---: |
| ShellSpec unchanged | 628.09 / 719.31 | 545.42 / 647.81 | 135.18 / 140.97 |
| ShellSpec changed | 779.55 / 814.62 | 690.17 / 734.98 | 134.75 / 136.98 |
| Annotated script unchanged | 11.54 / 13.28 | 12.02 / 13.96 | 0.89 / 1.07 |
| Annotated script changed | 12.75 / 14.27 | 13.62 / 16.21 | 0.77 / 0.95 |

The ShellSpec medians fell 13.2% and 11.5%, respectively. The script controls
were again slower despite no script source changes between the binaries. The
run does not establish why. Both Struo workflows remain slower than their
native controls on this fixture.

## Compiled built-in prelude reuse

`compiled-prelude` compares `e84417df` with process-local reuse of the frozen
built-in prelude. The same harness ran 20 alternating release pairs per
scenario on a 16-vCPU AMD EPYC Linux orb with approximately 7.8 GiB of visible
memory. Median / exploratory nearest-rank p95, ms:

| Scenario | Before | Prelude reuse | Native |
| --- | ---: | ---: | ---: |
| ShellSpec unchanged | 542.83 / 554.90 | 195.80 / 205.40 | 133.78 / 137.18 |
| ShellSpec changed | 673.75 / 691.09 | 330.45 / 339.10 | 133.31 / 135.91 |
| Annotated script unchanged | 10.54 / 11.97 | 10.26 / 11.19 | 0.77 / 0.98 |
| Annotated script changed | 11.75 / 12.41 | 11.35 / 13.17 | 0.68 / 0.81 |

ShellSpec medians fell by 64% and 51%, respectively. Direct ShellSpec still
leads in both cases. The script control's edited p95 rose; module reuse does
not target script execution. Each Struo run validated the normalized result
and matching log after timing. The fixture is generated by the harness and
does not use an external checkout.

## Root options invalidation

`root-options` compares published `667fb3c5` with the options correctness
fix. The fixture includes a regular root `.shellspec`. Twenty alternating
optimized release pairs per scenario, median / exploratory p95 in ms:

| Scenario | Before | Options fix | Native |
| --- | ---: | ---: | ---: |
| ShellSpec unchanged | 334.96 / 343.98 | 334.16 / 349.86 | 132.10 / 135.45 |
| ShellSpec changed | 465.48 / 482.47 | 466.98 / 479.12 | 131.85 / 134.75 |
| Annotated script unchanged | 9.66 / 10.33 | 9.50 / 10.55 | 0.60 / 0.67 |
| Annotated script changed | 10.81 / 11.72 | 10.57 / 11.47 | 0.61 / 0.70 |

The edit changes the spec, not the options file. Separate CLI regressions
exercise adding and changing regular options, editing linked options, and
preserving sandbox behavior. This is a correctness fix, not a measured speedup.

## Linux host-wait follow-up

`linux-host-wait-follow-up` compares `1acf1903` with `d03b6cc5`, which includes
the Linux host-command wait change (`7cdfaf96`) and other changes. This is a
comparison of two main revisions, not an isolated measurement of host waiting.
Twenty alternating pairs per scenario; median / exploratory p95 in ms:

| Scenario | Before | After | Native | Paired after / before |
| --- | ---: | ---: | ---: | ---: |
| ShellSpec unchanged | 288.30 / 308.84 | 289.61 / 300.93 | 135.02 / 136.56 | 0.989 |
| ShellSpec changed | 435.29 / 459.92 | 431.37 / 449.50 | 134.34 / 135.94 | 0.997 |
| Annotated script unchanged | 10.68 / 11.37 | 10.31 / 12.46 | 0.73 / 0.87 | 0.960 |
| Annotated script changed | 11.75 / 13.75 | 11.60 / 14.39 | 0.67 / 0.73 | 1.007 |

The last column is the median of per-round ratios. Both script p95s rose,
and native had the lower median in each scenario. Separate warm session
traces show pre-gate intervals of about 310 ms on the baseline and 260 ms
on the newer revision, measured from cached schema reuse. In both traces,
the CLI published test results within 15 ms of acquiring the gate. These
single observations locate most of the time before action execution but do
not isolate a particular operation or establish a speedup. The raw timed
rows, syscall summaries and cold and warm session traces are retained.

## Published scoped metadata and script sorting trial

`published-scoped-metadata.tar.gz` compares `d03b6cc5` with `203bb505`, which
includes both cached schema deduplication and scoped test metadata. Twenty
alternating optimized release pairs per scenario, median / exploratory p95
in milliseconds:

| Scenario | Previous main | Scoped metadata main | Native |
| --- | ---: | ---: | ---: |
| ShellSpec unchanged | 259.30 / 296.37 | 40.24 / 42.56 | 128.96 / 131.69 |
| ShellSpec changed | 372.15 / 383.10 | 165.62 / 169.63 | 125.45 / 127.90 |
| Annotated script unchanged | 8.14 / 8.63 | 7.87 / 8.95 | 0.47 / 0.49 |
| Annotated script changed | 8.83 / 9.12 | 8.47 / 8.80 | 0.46 / 0.48 |

ShellSpec beat native on all 20 cache hits and lost on all 20 edits. In a
separate 12-pair edit profile, ShellSpec took 126.29 ms from runner admission
through first output capture, versus 124.23 ms for native end to end. Struo
spent about 24 ms before the execution gate and another 8.47 ms from action
completion to result publication. These intervals do not isolate individual
operations. The archive contains the raw rows, checksums and phase traces.

`rejected-script-glob-sort.tar.gz` compares the same `203bb505` baseline with
an unpublished patch that removed a redundant script input sort. Review caught
increased peak memory with duplicate aliases in an earlier variant. The
measured patch retains per-pattern deduplication and its raw match limit.

| Scenario | Baseline | Candidate | Native |
| --- | ---: | ---: | ---: |
| ShellSpec unchanged | 42.28 / 44.86 | 42.52 / 44.50 | 132.44 / 133.49 |
| ShellSpec changed | 175.76 / 178.44 | 175.71 / 177.18 | 130.76 / 132.82 |
| Annotated script unchanged | 9.94 / 11.82 | 9.62 / 10.52 | 0.72 / 0.91 |
| Annotated script changed | 11.21 / 13.89 | 11.26 / 13.21 | 0.67 / 0.79 |

The candidate passed 57 exec examples with no failures and three opt-in
skips. It did not reduce path resolution calls or improve the edited median,
so it was dropped. The executed patch, test logs and all timings are retained.
