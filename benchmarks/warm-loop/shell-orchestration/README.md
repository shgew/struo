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
