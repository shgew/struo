# Missing-prefix path experiment

Walking missing suffixes with metadata before canonicalizing the closest existing ancestor did not establish a useful edit-build improvement. The experiment was rejected, and the subsequent descriptor-based experiment is a separate population.

## Identity and reproduction

The unpublished baseline is the retained memo/directory-reuse/Cargo-frontier candidate on Struo `51efc171e155643d295aac464cefb42c3205068c`. `inputs/source.patch` identifies that baseline. `inputs/candidate.patch` identifies this experiment, including its added deep-missing-alias assertions. `inputs/candidate.sha256`, `before/pins.json` and `after/pins.json` pin the binaries and source. This binary was built through `mise exec -- cargo build --locked --release -p struo-cli --bin struo -j2` with `CARGO_TARGET_DIR=/home/user/struo-footprints-target`.

`inputs/run.py` retains the fresh-consumer harness and exact environment. `diagnose.py before|after seed` creates independent local tool-cache archives; `diagnose.py before|after observe CASE ROUND` restores each independently. Three scenarios run in five rounds, before/after order reversed on even rounds. Each starts with a fresh checkout at the same canonical path and no outputs. Unpack is timed separately from the build. Dependencies are prefetched and offline, native profile defaults are unchanged, and OS caches are not flushed. No compilation, rendering or profiling runs alongside ordinary timing.

`inputs/meta.json` is historical baseline provenance, not metadata for this new experiment. The prepared fixture is the same pinned Helix source and branches described there. This is not a new native, mbx, warm-local or cloud-cache comparison.

## Results

Median unpack-plus-build seconds, n=5 per cell:

| Fresh consumer | Before | Missing-prefix candidate | Candidate pair wins |
| --- | --- | --- | --- |
| Unchanged | 6.448 | 6.170 | 4/5 |
| Leaf-comment commit | 18.726 | 18.774 | 2/5 |
| Core-comment commit | 18.074 | 18.045 | 2/5 |

Median paired candidate/baseline ratios are 0.987167, 1.003707 and 1.001679. Unchanged medians move more than paired ratios; leaf/core do not improve usefully. `summary.json` retains ranges and build-only medians. Five samples do not support build p95, parity or equivalence claims.

Separate syscall diagnostics count 2,754,159 → 2,751,193 readlink calls and 643,075 → 643,450 statx calls. The readlink reduction is only 0.108%. Traced elapsed times are not included above. Separate user-CPU captures are in `before/diagnostics` and `after/diagnostics`; inclusive parent/child samples overlap and exclude kernel time. The baseline leaf capture includes compiler children, not only Struo.

## Correctness and failures

`python3 summarize.py` checks 32 successful builds, 15 alternating pairs, exact embedded commits, help equality and 845 declared actions per build. Unchanged consumers hit every action; leaf/core consumers miss 16. Five additional successful profiles are separate. There is no new semantic-edit/revert control or unit/integration suite pass for this rejected executable; later descriptor-candidate tests are not its coverage.

The initial build ran out of disk before completing. `validation/build-disk-full.log` retains it. The retry builds successfully with its target on tmpfs after disposable mise download-cache removal. An attempted tool-install relocation led mise to reinstall tools; the saved original install archive was restored with original archived permissions, compared successfully and removed. `validation/mise-restore.log` records that comparison, and `inputs/mise-preservation.sha256` retains the archive identity. These are setup failures, not failed timed builds or samples silently removed.

## Evidence

`observations.log`, variant `samples.jsonl`, raw build/help/session logs, symbolic stacks, source patches and `summarize.py` remain. Raw perf files contain process-stack memory and are excluded from review exports. No commit, push, merge or animation was performed for this experiment.
