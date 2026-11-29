# Dockerfile analysis reuse

## Rejected intermediate metadata removal at `00c5acba`

[20 paired release rounds](runs/2026-11-29-00c5acba-snapshot-metadata/summary.json),
median / exploratory p95 in milliseconds:

| Scenario | Baseline | Candidate | Native Buildx | Candidate losses vs baseline / native |
| --- | ---: | ---: | ---: | ---: |
| Recipe and context edit | 167.1 / 182.1 | 167.5 / 184.5 | 49.5 / 55.0 | 11/20 / 19/20 |
| No-op | 76.9 / 81.8 | 76.8 / 81.2 | 46.3 / 50.7 | 8/20 / 20/20 |

The candidate omitted `--metadata-file` for intermediate snapshots only.
[Buildx](https://github.com/docker/buildx/blob/9e66234aa13328a5e75b75aa5574e1ca6d6d9c01/build/provenance.go)
then skipped collecting provenance for those metadata files after each solve.
The final metadata and exporters were unchanged, and paired Struo manifest
digests matched. All 44 Dockerfile prelude tests passed. Review found no
stock Buildx correctness blocker, but noted the cold upgrade of snapshot
cache entries and loss of per-step sidecars for consumers that read them
directly. The measured cases did not improve, so the patch was not adopted.

## Terminal COPY fusion control at `27fc5acc`

In the [20 release pairs](runs/2026-11-29-27fc5acc-terminal-copy/summary.json),
Struo auto edit was 206 / 277 ms versus 63 / 71 ms for native Buildx;
no-op was 86 / 110 ms versus 59 / 79 ms (median / exploratory p95).
Struo lost all 20 pairs in each case. Native solves once before running both
exporters. Auto mode additionally writes the COPY snapshot and imports it as
an OCI base for the final solve.

The [fusion control](runs/2026-11-29-27fc5acc-terminal-copy/fusion-observations.txt)
replayed the generated Buildx recipes with a fixed source mtime. Fusing COPY
and LABEL with the final exporters' timestamp rewrite changed the layer,
manifest, and archive. BuildKit v0.26.3's `rewriteRemoteWithEpoch` skips the
immutable base layer in the split path but rewrites it in the fused path.
Disabling the rewrite in the fused path matched archive bytes and layout on
this fixture alone; it still removes Struo's independently reusable COPY
snapshot for label-only edits. Bazel rules_oci can reuse declared blobs when
assembling an image, but does not implement BuildKit's export contract.
No production candidate or candidate timings are claimed.

## Release rebaseline at `e94dabd3`

[Clean release revision](runs/2026-11-29-e94dabd3-release-baseline/revision),
paired with Buildx v0.30.1 and BuildKit v0.26.3. Each row is 20 pairs;
times are median / exploratory nearest-rank p95 in milliseconds.

| Scenario | Struo | Native Buildx | Struo losses |
| --- | ---: | ---: | ---: |
| [Auto recipe and context edit](runs/2026-11-29-e94dabd3-release-baseline/auto/summary.json) | 197 / 208 | 58 / 71 | 19/20 |
| Auto no-op | 83 / 85 | 54 / 59 | 20/20 |
| [Whole-file context edit](runs/2026-11-29-e94dabd3-release-baseline/buildkit/summary.json) | 138 / 146 | 59 / 63 | 20/20 |
| Whole-file no-op | 77 / 84 | 56 / 59 | 20/20 |

The raw data retains the 1,058 ms native auto edit in round 10, the only
round Struo won. Both modes still run the client version and fresh builder
probes. The auto edit trace then runs one Buildx solve for the changed
instruction and one for export, including 12 Git subprocesses in total.
Whole-file mode invokes one solve. This rebaseline does not isolate changes
against a previous Struo release and contains no candidate binary.

## Rejected Buildx Git metadata omission

[Same-revision release pairs](runs/2026-11-29-d9fadb99-rejected-git-info/summary.json)
at `d9fadb99`, with 20 rounds per scenario. Median / exploratory p95 in ms:

| Auto mode | Baseline | Candidate | Native Buildx |
| --- | ---: | ---: | ---: |
| Recipe and context edit | 202 / 206 | 196 / 201 | 58 / 60 |
| No-op | 90 / 94 | 91 / 95 | 53 / 55 |

`BUILDX_GIT_INFO=false` removed all 12 Git subprocesses from the traced edit.
The candidate lost 2/20 edit pairs and 11/20 no-op pairs to Struo baseline,
and all pairs to native. All 45 Dockerfile prelude tests passed after the
change, and the harness verified equal baseline and candidate manifest digests.
The broader change was rejected: [Buildx v0.30.1](https://github.com/docker/buildx/blob/9e66234aa13328a5e75b75aa5574e1ca6d6d9c01/build/git.go)
adds VCS data to solve options independently of exported attestations.
[BuildKit v0.26.3](https://github.com/moby/buildkit/blob/c70e8e666f8f6ee3c0d83b20c338be5aedeaa97a/frontend/dockerfile/builder/build.go)
forwards solve options to custom frontends, and its history uses the VCS
source for repository filtering. In contrast, [rules_oci](https://github.com/bazel-contrib/rules_oci/blob/b08db23806ae39a7ca37369f23f814e3a788bdf9/oci/private/image.bzl)
assembles image configuration from declared inputs. Disabling the probe by
default would alter behavior even where stock image contents stayed equal.

## Bounded host-command wait release baseline

[Release `d03b6cc5`](runs/2026-11-29-d03b6cc5-release-baseline/revision),
including the faster Linux host-command wait, versus BuildKit v0.26.3.
Each row is 20 pairs, median / exploratory p95 in milliseconds:

| Scenario | Struo | Buildx | Struo losses |
| --- | ---: | ---: | ---: |
| [Auto recipe and context edit](runs/2026-11-29-d03b6cc5-release-baseline/auto/summary.json) | 203 / 216 | 59 / 64 | 20/20 |
| Auto no-op | 90 / 94 | 56 / 61 | 19/20 |
| [Whole-file context edit](runs/2026-11-29-d03b6cc5-release-baseline/buildkit/summary.json) | 145 / 153 | 59 / 62 | 20/20 |
| Whole-file no-op | 86 / 91 | 57 / 62 | 20/20 |

The traces still show the version and fresh builder probes in both modes.
Auto runs Buildx for the changed instruction and then for export. The previous
Struo binary was not included in these pairs, so the differences from the
previous run cannot be attributed to the host wait change alone.

## Selective resolver loading release baseline

Clean release `1acf1903a3bf8775c3a5dcf4903a24586e94e6af` versus pinned
BuildKit v0.26.3, 20 pairs, median / exploratory p95 in milliseconds:

| Scenario | Struo | Buildx |
| --- | ---: | ---: |
| [Auto recipe and context edit](runs/2026-11-29-1acf1903-release-baseline/auto/summary.json) | 252 / 282 | 71 / 86 |
| Auto no-op | 107 / 125 | 60 / 67 |
| [Whole-file context edit](runs/2026-11-29-1acf1903-release-baseline/buildkit/summary.json) | 160 / 169 | 68 / 80 |
| Whole-file no-op | 94 / 97 | 58 / 62 |

Struo lost all 20 pairs in each row. The edit traces show a Buildx version
probe and a fresh builder inspection in both modes. Auto then invokes Buildx
twice, for the changed instruction and the final export. The worker was
restarted with fresh snapshot metadata and external telemetry exporters disabled
before the measured run. These are paired comparisons with native, not paired
comparisons against the previous Struo binary.

## Combined resolver baseline and rejected scratch experiment

Clean, optimized Struo at `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d`
versus native Buildx, 20 pairs per row, median / exploratory p95 in seconds:

| Scenario | Struo | Buildx |
| --- | ---: | ---: |
| [Auto recipe and context edit](runs/2026-11-29-667fb3c5-release-baseline/auto/summary.json) | 0.324 / 0.547 | 0.078 / 0.138 |
| Auto no-op | 0.174 / 0.276 | 0.068 / 0.125 |
| [Whole-file context edit](runs/2026-11-29-667fb3c5-release-baseline/buildkit/summary.json) | 0.242 / 0.254 | 0.075 / 0.082 |
| Whole-file no-op | 0.165 / 0.169 | 0.071 / 0.079 |

Buildx won every pair. The next candidate skipped staging the empty scratch
layout before the first `COPY`. An adversarial source review found no blocker,
but both release smoke runs rejected the candidate on digest equality. With
both source mtimes fixed at zero, the baseline and candidate still produced
different layer mtimes and digests. The candidate was not timed or shipped.
The [layer observations](runs/2026-11-29-667fb3c5-rejected-scratch/layer-observations.json),
logs and patch are retained with the rejected experiment.

## Terminal labels and export, reviewed release candidate

This [paired run](runs/2026-11-29-5452b869-terminal-labels/summary.json) used
release builds of `5452b869e25d2c044d6decf466908031d3797c8e`, including shared
prelude reuse, with and without the retained candidate patch. Build command:
`mise exec -- cargo build --release -p struo-cli --locked -j 4`.

| 20 pairs, median / exploratory p95 (seconds) | Struo baseline | Candidate | Native Buildx |
| --- | ---: | ---: | ---: |
| Recipe comment and context edit | 0.238 / 0.273 | 0.187 / 0.209 | 0.055 / 0.061 |
| No-op | 0.080 / 0.092 | 0.078 / 0.088 | 0.050 / 0.057 |

The candidate won all 20 edit pairs and 16 no-op pairs against baseline.
Both Struo routes produced identical manifest digests in every pair, and
the trace confirmed three Buildx builds before and two after. Native Buildx
won every pair. Treat the smaller no-op difference as exploratory. A
[separate baseline-only run](runs/2026-11-29-5452b869-release-baseline/auto/summary.json)
on the same revision was slower for all tools, so use the in-run pairs
rather than comparing numbers between runs. The
[whole-file control](runs/2026-11-29-5452b869-release-baseline/buildkit/summary.json)
is unchanged by this patch.

## Terminal labels and export, first release experiment

This [paired run](runs/2026-11-29-3944091b-terminal-labels/summary.json) applies
the retained Starlark patch to the same `3944091b` release revision below.
The candidate moves trailing `LABEL` instructions into the export, leaving
the preceding filesystem snapshot independently cacheable. The two Struo
binaries produced the same manifest digest in every pair. The untimed edit
trace drops from three Buildx builds to two, retaining both fresh probes.

| 20 pairs, median / exploratory p95 (seconds) | Struo baseline | Candidate | Native Buildx |
| --- | ---: | ---: | ---: |
| Recipe comment and context edit | 0.349 / 0.537 | 0.256 / 0.401 | 0.077 / 0.121 |
| No-op | 0.114 / 0.174 | 0.106 / 0.168 | 0.075 / 0.123 |

The candidate lost 0 edit and 5 no-op pairs to baseline and every pair to
native. This first binary predates the review fix that attaches original
LABEL line numbers to the export action's display name. It does not measure
the subsequent shared prelude-loading change.

## Optimized shared baseline

The clean shared revision `3944091b345d977f61d31f628f0a245d58c8977b` was built
with Rust 1.99.0 using `mise exec -- cargo build --release -p struo-cli --locked -j 4`.
Each cell has 20 paired samples, median / exploratory nearest-rank p95 in
seconds. The native no-op still runs Buildx and exports. The two Docker routes
share the rootless BuildKit solver across pairs, with alternating tool order.

| Route | Scenario | Release Struo | Native Buildx |
| --- | --- | ---: | ---: |
| [Whole file](runs/2026-11-29-3944091b-release-baseline/buildkit/summary.json) | Context edit | 0.174 / 0.191 | 0.075 / 0.086 |
| Whole file | No-op | 0.098 / 0.112 | 0.073 / 0.083 |
| [Auto instructions](runs/2026-11-29-3944091b-release-baseline/auto/summary.json) | Recipe comment and context edit | 0.294 / 0.324 | 0.068 / 0.077 |
| Auto instructions | No-op | 0.095 / 0.108 | 0.064 / 0.070 |

Struo was slower in every pair. On the untimed auto edit trace, Struo runs
three `buildx build` commands (COPY, LABEL, export), plus fresh version and
builder bootstrap checks. Whole-file Struo and native each run one build.
This makes per-instruction execution on edits the next target to investigate,
not duplicate parsing. The historical debug experiments below are diagnostics,
not release comparisons. To reproduce the release baseline, pass `-` as the
candidate, and use `--instructions --edit-recipe` for the auto arm.

## Historical debug experiments

Measured on a Linux orb with Rust 1.99.0, Docker 28.5.2, Buildx 0.30.1 and
rootless BuildKit 0.26.3 using its native snapshotter. The pinned source base is
`1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`. Both Struo binaries use the
unoptimized dev profile with debug info and incremental codegen off. The
candidate includes an unrelated OCI import experiment that this fixture never
calls. The shared runtime baseline was not available in this checkout.

## Auto instruction dispatch

Times are median / exploratory nearest-rank p95, with 20 samples per cell.

| Scenario | Old Struo | Candidate | Native Buildx |
| --- | ---: | ---: | ---: |
| Warm context edit | 0.550 / 0.623 s | 0.531 / 0.915 s | 0.082 / 0.105 s |
| Unchanged context | 0.319 / 0.363 s | 0.304 / 0.398 s | 0.070 / 0.077 s |

The candidate passes the parsed recipe from auto-mode dispatch to instruction
analysis. It removes one recipe open in the edit trace without changing
BuildKit's fresh builder probes or whole-file reads. The fixture puts 500
labels in a single instruction so the benchmark does not generate 500 builds.
Old and candidate Struo produced matching manifest digests in every pair.
Native Buildx solves the complete recipe in one invocation rather than per
instruction; its different image history permits a different manifest digest.
The harness verifies the same labels and payload across all three outputs.

The candidate lost 6 edit and 7 unchanged pairs to old Struo, with worse
exploratory p95 in both cases. It lost every pair to native Buildx. The
median gain does not establish a reliable improvement. `results-auto/`
contains the candidate patch, all 20 pairs per scenario, and untimed
seed and trace evidence.

Payload-only edits may replay analysis. A second run with `--edit-recipe`
also changes a trailing comment each edit round, invalidating the recorded
recipe digest without changing image contents. The untimed recipe-edit trace
shows three workspace Dockerfile opens before and two after.

| Scenario | Old Struo | Candidate | Native Buildx |
| --- | ---: | ---: | ---: |
| Warm recipe and context edit | 0.947 / 1.176 s | 0.958 / 1.231 s | 0.132 / 0.221 s |
| Unchanged context | 0.505 / 0.611 s | 0.505 / 0.582 s | 0.138 / 0.170 s |

The candidate lost 13 edit and 7 unchanged pairs to old Struo in this arm
and every pair to Buildx. These are separate runs, not comparisons across
arms. The extra open was removed, but the forced-analysis case did not show
a wall-clock win. The paired samples and traces are in `results-recipe/`.

## Rejected whole-file reuse

| Scenario | Old Struo | Candidate | Native Buildx |
| --- | ---: | ---: | ---: |
| Warm context edit | 0.425 / 0.470 s | 0.382 / 0.406 s | 0.064 / 0.088 s |
| Unchanged context | 0.367 / 0.387 s | 0.316 / 0.337 s | 0.059 / 0.064 s |

Values are median / exploratory nearest-rank p95, with 20 samples per cell.
This earlier candidate is not suitable for shipping: it dropped the late
ONBUILD metadata read, which can miss an edit made while Buildx bootstraps.
The candidate was slower than old Struo in 8 edit pairs and 2 unchanged-input
pairs, and slower than Buildx in every measured pair. There is no native parity.
The untimed trace shows one fewer workspace Dockerfile open by Struo; both
fresh Buildx probes still execute. The timing difference need not all be caused
by the removed open and parse.

This synthetic fixture uses 500 unique image labels and a changing text file
copied into a scratch image. Both Struo modes use cacheable whole-file builds
with the filesystem watcher disabled. Native Buildx uses the same two OCI
exporters, platform, image name and reproducibility options. It still runs its
solver and exporters on unchanged input. The BuildKit cache is shared across
the three modes, so a later member of an edit round can benefit from a prior
solve. The harness varies the order; this does not measure independent cold
workers or native Dockerfile instruction-mode parity.

For the whole-file case, manifest digests agree across all three exporters.
In both experiments the harness verifies manifest, config and layer digests
in the archive and layout and the edited file inside the layer. Struo must
report a miss on edits and a hit on unchanged inputs. Seeds and traces are
recorded but excluded from timing. The results retain binary digests, all wall
timings and losses, CLI output, session logs, and the untimed process and
file-open traces.

To repeat, configure a dedicated Buildx builder with the `remote` driver and
keep Docker and its Buildx plugin on the same paths for all samples:

```sh
python3 benchmarks/dockerfile-orchestration/run.py \
  /path/to/old/struo /path/to/new/struo builder /path/to/new/results --instructions
```

BuildKit's sources distinguish [solver cache-key lookup](https://github.com/moby/buildkit/blob/c70e8e666f8f6ee3c0d83b20c338be5aedeaa97a/solver/edge.go#L194-L216)
from [OCI export](https://github.com/moby/buildkit/blob/c70e8e666f8f6ee3c0d83b20c338be5aedeaa97a/exporter/oci/export.go#L134-L228).
The auto-only candidate avoids duplicate Starlark parsing during analysis,
not solver work. It keeps BuildKit builder probes, fallback behavior and
pinned-base checks at their original points. Omit `--instructions` to measure
the earlier whole-file case with its original candidate.
