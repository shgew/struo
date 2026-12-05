# Helix combined cache integration versus mbx

This unpublished diagnostic compares the integrated graph and cache changes,
including incremental validation and in-place scheduler updates, with the earlier
hidden-ticker candidate and mbx 2.0.0. It is not an isolated measurement of either
validation or scheduler A.

## Workload and reproduction

Run `execute.sh`, then `python3 verify.py`, on an otherwise idle host with the
pinned binaries and fixture available. The scripts refuse existing observations.
The fixture and exact commands are retained under `inputs/`; binary checksums
are captured before any build and checked again for every observation.

Each observation clones the same fixture branch at the same working path with
empty outputs and tool caches, unpacks that tool's independently created seed,
then builds. Seed creation and compression are outside the consumer timer and
reported separately. The primary metric includes archive unpacking plus build
time. Tool order reverses in alternate rounds. Each cell has five observations,
which do not support p95 or parity claims.

These are same-host local-cache archive consumers, not cloud-cache transfers,
cold-clean builds or compiler-warm local edits. Dependencies are prefetched,
Cargo is offline, OS caches are not flushed, and native incremental defaults
are preserved. mbx's default disk policy is not overridden: observations require
more than 5 GiB free after the build.

## Correctness and limitations

Every build must produce a runnable `hx` with the expected Git revision and
semantic marker, and succeed with `--help`. The verifier compares version and
help output across tools, verifies all no-change Struo actions were hits, and
requires all 54 builds, including three independent seeds and the six Cargo,
Struo and mbx semantic-change/revert controls.

The semantic checks operate on independent fresh consumers. They do not establish
correctness for successive warm edits. Dependency changes, compiler-option
changes and removed-source controls are not part of this run. There is no
measured peak-memory comparison or Codex/Bazel comparison.

## Results and evidence

The verifier passed all 54 builds. Median unpack-plus-build seconds, n=5 per cell:

| Fresh local-cache consumer | Earlier candidate | Combined candidate | mbx 2.0.0 |
| --- | ---: | ---: | ---: |
| Unchanged | 7.920 | 3.768 | 2.511 |
| Leaf-comment commit | 14.117 | 12.472 | 5.396 |
| Core-comment commit | 14.422 | 15.427 | 5.604 |

Combined/earlier median paired ratios are 0.6198, 0.8835 and 0.8750, with
5/5, 4/5 and 4/5 wins. The core ratio of medians is 1.0697, a 7.0% loss,
despite four paired wins. Ranges are broad: core totals span 13.996–25.304 s
before and 12.206–22.904 s after. This run does not establish a general core
speedup. mbx wins all 15 pairs; Struo does not establish parity.

Independent seed build costs were 37.748 s before, 34.834 s after and 29.294 s
for mbx, with another 0.543, 0.511 and 2.451 s to compress their archives.
Seeds ran in that order with unflushed OS caches. They are acquisition costs,
not an alternating cold-build comparison. The unchanged consumer replayed all
845 declared Struo actions as hits in both versions. Leaf and core consumers
each executed 16 non-hit actions in both versions.

The host retained unrelated test artifacts in RAM-backed storage. No other
build or rendering ran during measurement, but these resource conditions and
five observations limit generalization. This run does not supersede the
historical compiler-warm editing population.

`meta.json` identifies the normal release build at
`c86a3385db9414a562a87f2b75c5d06d0f162090`, its checksum, the older candidate,
fixture and host. `summary.json` regenerates through `verify.py`; `before/`
and `after/` retain all samples, output checks and logs. `seed-archives.sha256`
records the disposable seed archive identities. The two preceding invalid
attempts remain in sibling directories with their failures.
