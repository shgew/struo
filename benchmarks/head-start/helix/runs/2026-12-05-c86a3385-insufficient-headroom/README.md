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

This attempt is invalid and incomplete. The first mbx consumer was rejected by
the disk-headroom guard after its cache archive had been restored. Its seed also
ended below the required 5 GiB free-space threshold. The retained Struo samples
and seed costs are not a valid mbx comparison and must not be used as such.

`aborted.log` retains the failure. The replacement run is
`../2026-12-05-c86a3385-combined-cache-integration`, with new independent seeds
and additional disk space. No cache policy or disk guard was weakened.
