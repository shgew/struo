# Local OCI import orchestration

Compare the old three-action import with direct extraction to the declared
layout inside Struo's copied-inputs sandbox. Both paths still produce the
deterministic archive and its SHA-256 sidecar. The change does not modify
Dockerfile or BuildKit execution.

## Release rebaseline at `e94dabd3`

[Clean release revision](runs/2026-11-29-e94dabd3-release-baseline/revision),
paired with GNU tar 1.35 on tmpfs using the same 16 MiB layer. Each row is 20
pairs; times are median / exploratory nearest-rank p95 in milliseconds.

| Scenario | Struo | GNU tar control | Struo losses |
| --- | ---: | ---: | ---: |
| [Warm edit](runs/2026-11-29-e94dabd3-release-baseline/summary.json) | 85 / 90 | 18 / 19 | 20/20 |
| No-op | 35 / 37 | 18 / 19 | 20/20 |

The native no-op repeats extraction, repacking, and hashing; it does not
implement cache reuse. The untimed Struo edit trace still shows a fresh tar
version probe and two full layer copies. The harness verified each archive's
checksum, cache restore after deleting outputs, and preservation of the last
successful outputs after a truncated input. No candidate binary was measured.

## Scratch intermediate trial at `e94dabd3`

The [paired release trial](runs/2026-11-29-e94dabd3-scratch-intermediate/summary.json)
marked only tar's scratch output as intermediate. It kept the fresh version
probe, both layer copies, and the existing publication order. Times are median /
exploratory p95 in milliseconds, with 20 pairs per scenario.

| Scenario | Baseline | Candidate | GNU tar control | Candidate losses vs baseline |
| --- | ---: | ---: | ---: | ---: |
| Warm edit | 83.8 / 88.7 | 83.8 / 92.5 | 18.1 / 19.0 | 9/20 |
| No-op | 34.5 / 37.9 | 34.6 / 37.6 | 17.5 / 26.5 | 10/20 |

The candidate lost every pair to native. After deleting public outputs and
scratch, an all-hit replay restored matching public outputs but left candidate
scratch absent. With the layout copy entry also removed, it recovered scratch
and reran only the layout copy, preserving exact archive bytes and checksum.
Review found no correctness blocker, but when scratch is absent from local
CAS, a remote hit may still leave it absent locally and force repeated walks
of the target's actions.
Because the pinned edit and no-op cases did not improve, the candidate was not
adopted. The patch, red/green test logs, replay control, and raw profiles are
retained with the samples.

## Rejected tar version probe reuse

[Same-revision release pairs](runs/2026-11-29-d03b6cc5-rejected-tar-probe/summary.json)
at `d03b6cc5`, 20 rounds on tmpfs with a 16 MiB layer, median / exploratory
p95 in milliseconds:

| Scenario | Baseline | Cached probe | GNU tar control |
| --- | ---: | ---: | ---: |
| Warm edit | 90 / 92 | 87 / 91 | 18 / 18 |
| No-op | 41 / 44 | 38 / 42 | 17 / 19 |

The candidate lost 2/20 pairs per scenario to Struo and 20/20 to native.
It passed the archive-edit and executable-replacement test and kept all three
import actions. Review found that a PATH-selected wrapper can delegate to a
separate executable. With the archive and wrapper unchanged, changing only
the delegate's version banner caused a miss on baseline and a stale hit on
the candidate. The release rerun confirmed this with both binaries. The
candidate is rejected and the production code retains the fresh probe. GNU
tar's extraction path and Bazel rules_oci's content-integrity checks are
unchanged by this experiment.

## Bounded host-command wait release baseline

[Release `d03b6cc5`](runs/2026-11-29-d03b6cc5-release-baseline/summary.json)
versus GNU tar 1.35, 20 pairs on tmpfs with a 16 MiB layer, median /
exploratory p95 in milliseconds:

| Scenario | Struo | GNU tar control | Struo losses |
| --- | ---: | ---: | ---: |
| Warm edit | 100 / 106 | 20 / 20 | 20/20 |
| No-op | 43 / 46 | 19 / 20 | 20/20 |

The trace still records the tar version probe, the input copy, and two copies
of the layer. The native no-op control repeats extraction, repacking, and
hashing. The previous Struo binary was not included in these pairs.

## Selective resolver loading release baseline

[Clean release `1acf1903`](runs/2026-11-29-1acf1903-release-baseline/summary.json)
versus GNU tar 1.35, 20 pairs on tmpfs with a 16 MiB layer, median /
exploratory p95 in milliseconds:

| Scenario | Struo | GNU tar control | Struo losses |
| --- | ---: | ---: | ---: |
| Warm edit | 102 / 111 | 18 / 19 | 20/20 |
| No-op | 51 / 52 | 17 / 21 | 20/20 |

The trace still records the initial input copy and two 16,782,545-byte layer
copies. GNU tar still repacks and hashes on no-op, so this compares overhead,
not equivalent caches.

## Rejected direct layout with remote publication changes

The [20-pair diagnostic run](runs/2026-11-29-3765d90c-rejected-dev/summary.json)
paired the original unoptimized baseline with an unoptimized candidate based
on `3765d90cb5741839863014f0fc5e6d39813f2735`. Median / exploratory p95, in
milliseconds:

| Scenario | Baseline | Candidate | GNU tar control | Candidate losses |
| --- | ---: | ---: | ---: | ---: |
| Warm edit | 407 / 414 | 434 / 441 | 18 / 18 | 20/20 |
| No-op | 151 / 153 | 198 / 204 | 17 / 20 | 20/20 |

The two Struo binaries use different source revisions, so the loss is not
attributable to extraction alone. The run verified equal Struo archives and
checksums, the expected miss counts, cache restoration, and preservation on a
malformed replacement. The candidate was not shipped: independent review
found that a remote action could still fail after replacing outputs, that
nonzero-only success policies could lose outputs on a warm hit, and that
private response-file staging bypassed the shared transfer budget. The
existing generic tar extraction action skips hard links, so it is not a
drop-in replacement for external tar on existing inputs.

## Rebased release profile and rejected direct layout

[Revision e54b6bfe](runs/2026-11-29-e54b6bfe-release-baseline/summary.json)
was built with `mise exec -- cargo build --release -p struo-cli --locked -j 4`
and measured on tmpfs with 20 paired rounds and a 16 MiB layer. Median /
exploratory nearest-rank p95, in milliseconds:

| Scenario | Release Struo | GNU tar control | Struo losses |
| --- | ---: | ---: | ---: |
| Warm edit | 104 / 112 | 18 / 19 | 20/20 |
| No-op | 51 / 53 | 18 / 20 | 20/20 |

The trace contains two copies of the 16,782,545-byte layer. Direct layout
extraction with explicit cleanup could remove one, but review found that cleanup
can discard an overlapping input and that a failed remote action can replace
the previously published layout without updating its archive or checksum. This
round leaves the scratch publication boundary in place. The raw archive includes
the trace, session logs, and the failed test for the proposed two-action graph.

## Optimized shared baseline

The clean shared revision `3944091b345d977f61d31f628f0a245d58c8977b` was built
with Rust 1.99.0 using `mise exec -- cargo build --release -p struo-cli --locked -j 4`.
The [release run](runs/2026-11-29-3944091b-release-baseline/summary.json) compares
the unmodified three-action import to GNU tar with 20 samples each, median /
exploratory nearest-rank p95 in seconds:

| Scenario | Release Struo | GNU tar control |
| --- | ---: | ---: |
| Warm edit | 0.159 / 0.192 | 0.028 / 0.029 |
| No-op | 0.041 / 0.048 | 0.028 / 0.031 |

GNU tar repeats the import and repack even on unchanged input. This is an
overhead floor, not a comparison of equivalent cache features. No candidate
was measured in release. Reproduce with the command below, omitting `--candidate`.

## Results, 2026-11-29

Wall-clock seconds, median / exploratory nearest-rank p95. Each cell has 20
observations. The native control invokes GNU tar to extract and deterministically
repack the archive, then hashes it. It has no graph cache, sandbox, or CAS; its
no-op column redoes the work. It is an overhead floor, not a BuildKit comparison.

| Run | Scenario | Old Struo | Direct-layout Struo | GNU tar control |
| --- | --- | ---: | ---: | ---: |
| [Paired](results/paired/summary.json) | Warm edit | 0.515 / 0.556 | 0.510 / 0.553 | N/A |
| Paired | No-op | 0.184 / 0.218 | 0.178 / 0.192 | N/A |
| [With native](results/native/summary.json) | Warm edit | 0.476 / 0.489 | 0.475 / 0.502 | 0.026 / 0.027 |
| With native | No-op | 0.170 / 0.177 | 0.165 / 0.171 | 0.025 / 0.027 |
| [Controlled native environment](results/native-controlled/summary.json) | Warm edit | 0.508 / 0.544 | 0.478 / 0.526 | 0.027 / 0.031 |
| Controlled native environment | No-op | 0.180 / 0.191 | 0.172 / 0.185 | 0.028 / 0.031 |

The candidate was slower in 7/20, 10/20 and 3/20 edit pairs, and in 3/20, 0/20
and 2/20 no-op pairs, respectively. The second edit p95 regressed. The final
control invokes the exact GNU tar binary recorded in the metadata and clears
its environment. The edit improvement varies by run, and native parity is not
met. The syscall traces confirm that the candidate removes one 16,782,545-byte
layer copy per traced edit. Source staging and sandbox copy-back remain.

The pinned baseline is `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3` from
`origin/main`. The candidate is the same revision plus the direct-layout
implementation. Both binaries were built in the Linux orb with Rust 1.99.0,
`CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 mise exec -- cargo build -p struo-cli --locked -j 6`.
These are unoptimized builds, not release numbers. The metadata records the
binary checksums, Python and tar versions, and CPU affinity. Struo used only its
local cache, with the filesystem watcher disabled for both binaries.

```sh
python3 benchmarks/oci-import/run.py \
  --baseline /path/to/baseline/struo --candidate /path/to/candidate/struo \
  --out /path/to/new/results --rounds 20 --mib 16 --profile --native
```

Omit `--native` for the original Struo-only comparison. Use a build matching the
baseline action graph: the harness verifies all three baseline misses and both
candidate misses on each edit. Each mode gets its own workspace, home and cache.
Order alternates, with the native control rotating among positions. The offline
fixture generates an OCI layout with one seeded 16 MiB payload, and each edit
changes the real image configuration (`REVISION`). Fixture generation, output
verification, seeds and syscall traces are outside the measured summary. Inputs
are warm in the filesystem cache. The output directory can consume about 2 GiB
while the two Struo caches are retained; preserve `raw/` and the JSON results,
then remove the per-mode working directories if no longer needed.

Every build validates each layout and archive member against independently
generated content and checks the SHA-256 sidecar. Each pair must use the same
source bytes and produce byte-identical Struo archives. GNU tar uses a different
tar encoding, so its contents and its own sidecar are checked rather than its
bytes compared to Struo's. The restore controls remove outputs and require zero
misses. Truncated replacements must fail and leave the last good outputs intact.

The `results/` directories retain all samples, session logs, CLI output and
syscall traces. The first archive also contains the initial baseline profile
and the failed first candidate seed. That rejected candidate used host directory
setup for `tar -C`; the directory was absent inside the sandbox. It was corrected
before any paired timings, without creating or cleaning the published layout
before the action runs.

## Native source references

- GNU tar 1.35 dispatches extraction through [`read_and(extract_archive)`](https://git.savannah.gnu.org/cgit/tar.git/tree/src/tar.c?id=e545d446dfe6564265cdf4186641ee76f4acc7fa#n2823);
  its [extractor](https://git.savannah.gnu.org/cgit/tar.git/tree/src/extract.c?id=e545d446dfe6564265cdf4186641ee76f4acc7fa#n1791)
  consumes entries directly into the chosen directory. The control adds repacking
  and SHA-256 generation because extraction alone does not produce either output.
- Bazel rules_oci distinguishes [digest-pinned downloads and hardlinking the output tree](https://github.com/bazel-contrib/rules_oci/blob/b08db23806ae39a7ca37369f23f814e3a788bdf9/oci/private/pull.bzl#L146-L223)
  from [image composition](https://github.com/bazel-contrib/rules_oci/blob/b08db23806ae39a7ca37369f23f814e3a788bdf9/oci/private/image.sh#L33-L46),
  which uses tree-artifact symlinks only when enabled and otherwise copies. This
  change does not introduce hardlinks to mutable workspace paths or adopt those
  Bazel-specific assumptions.
- BuildKit v0.26.3 separately [queries solver cache keys](https://github.com/moby/buildkit/blob/c70e8e666f8f6ee3c0d83b20c338be5aedeaa97a/solver/edge.go#L194-L216)
  and [commits and exports an image](https://github.com/moby/buildkit/blob/c70e8e666f8f6ee3c0d83b20c338be5aedeaa97a/exporter/oci/export.go#L134-L228).
  A warm solver is not the same as skipping image export through Struo's cache.
