# Go warm-loop benchmark

This local-cache benchmark compares Struo and the Go toolchain on the vendored
`hey` v0.1.4 checkout at `af177063f85bd935c55f1f2ee59c2898d9654f82`. It measures
steady-state build no-ops, warm executable edits, and native graph discovery
with and without edits. It does not measure cold builds, remote caching,
unvendored module acquisition, cgo, or larger workspaces.

```sh
mise exec -- python3 benchmarks/warm-loop/go/run.py \
  /tmp/sg-run --before /path/to/before/struo --after /path/to/after/struo \
  --native --runs 20 --trace
```

The harness keeps independent live checkouts and caches for each mode and for
discovery versus builds. It seeds them outside the timed samples, then varies
execution order each round. Both build commands use a vendored, CGO-disabled
Go 1.27.3 build with `-trimpath` and `-buildvcs=false`. Every timed edit replaces
the same CLI error string with the same unique value in each checkout. The
harness runs each built executable outside the timer to check that exact value.
Discovery compares both Struo and native Go output with their validated seeds.
The Go package-listing control is `go list -e -deps -test` with the same JSON
fields as the published Struo resolver; it does not construct a Struo target
graph. The optional descendant exec traces run after all timed samples and do
not show work done inside an already-running watcher. p95 is exploratory nearest-rank;
all measured samples, including outliers, contribute to the statistics.

## Published-main control, 2026-11-29

Struo source: `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`, built with local
Rust 1.99.0, `CARGO_PROFILE_RELEASE_LTO=false`,
`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`, and `CARGO_INCREMENTAL=0`.
Linux x86-64 orb, 16 CPUs and 8 GiB RAM; change tracker enabled; no remote cache.
Each cell contains 20 successful untraced runs from one interleaved control.
These historical wall times include Python's exponential child-wait polling
because the timed subprocess had a timeout. The coarse plateaus in the raw
samples show this especially for short commands. The current harness waits
without polling; don't use the historical numbers for parity or speedup claims.

| Scenario | Struo median / p95 | Native Go median / p95 |
| --- | ---: | ---: |
| Build no-op | 15.6 / 31.6 ms | 63.9 / 64.1 ms |
| Warm executable edit | 514.7 / 514.7 ms | 264.4 / 314.5 ms |
| Unchanged discovery | 214.1 / 214.2 ms | 31.9 / 32.0 ms |
| Discovery after an edit | 214.2 / 264.5 ms | 32.0 / 64.2 ms |

The unchanged Struo build trace starts no Go subprocesses and its session log
records a build-receipt hit. Both discovery traces run `go env`, `go list -m`,
and `go list -e -deps -test`. The warm build trace runs these discovery probes,
`go version`, a second `go env`, `go build`, and a Go telemetry subprocess.
The action's isolated environment can cause Go to start its telemetry subprocess
more often than the native command. That is part of end-to-end build time, not
resolver time. This control predates the incoming Go resolver and runtime
changes and does not measure their effects.

Sources consulted: Go 1.27.3's `cmd/go/internal/work` [`buildActionID` and
`linkActionID`](https://github.com/golang/go/blob/go1.27.3/src/cmd/go/internal/work/exec.go)
hash source, tool/configuration and dependency identities separately for compile
and link. [`useCache`](https://github.com/golang/go/blob/go1.27.3/src/cmd/go/internal/work/buildid.go)
also recognizes the embedded identity in an existing executable. Struo's
baseline already keeps `GOCACHE`, so a new incremental store is not an answer to
the measured discovery overhead. At rules_go
`77c0c68e5b79a571534a574e1b72af73e3ae0382`,
[`emit_archive`](https://github.com/bazel-contrib/rules_go/blob/77c0c68e5b79a571534a574e1b72af73e3ae0382/go/private/actions/archive.bzl)
declares separate compiler-export and link archives, with distinct dependency
inputs; [`compilepkg`](https://github.com/bazel-contrib/rules_go/blob/77c0c68e5b79a571534a574e1b72af73e3ae0382/go/tools/builders/compilepkg.go)
generates import and embed configuration before invoking the compiler. That
design is useful for examining action granularity, not a drop-in replacement
for native package resolution or its safety checks.

See [metadata](published-main/meta.json), [summary](published-main/summary.json),
[raw timings](published-main/samples.jsonl), and the
[raw archive](published-main/evidence.tar.gz) for the successful commands,
stdout, stderr, process traces, and per-invocation Struo logs. The archive
includes `SHA256SUMS` for checking the extracted evidence.

## Rejected trial: combine the Go version and environment probes

Before: Struo `04f309f4836a599325cc924bf2b306d97687a413`. After: that same
revision plus `candidate.patch` in the raw evidence archive. Both use
the build flags above. This run used the corrected blocking wait and normal
info logging. Every cell has 20 timed runs, interleaved across all three
modes, plus one untimed trace. All paired source hashes and all 120 timed
executable checks matched.

| Scenario | Before median / p95 | Trial median / p95 | Native Go median / p95 |
| --- | ---: | ---: | ---: |
| Build no-op | 14.2 / 15.3 ms | 15.3 / 18.0 ms | 33.3 / 35.8 ms |
| Warm executable edit | 482.9 / 525.2 ms | 470.7 / 529.5 ms | 239.5 / 330.1 ms |
| Unchanged discovery | 161.6 / 171.4 ms | 164.8 / 194.7 ms | 22.2 / 27.1 ms |
| Discovery after an edit | 177.1 / 193.3 ms | 177.0 / 196.8 ms | 23.0 / 26.4 ms |

The trial removed one of seven Go driver launches in the warm-edit trace.
All three build traces used the same Go executable and matching build flags.
The matched median warm-edit delta was only −4.1 ms versus the baseline and
+202.2 ms versus native Go. The trial's p95 was worse than the baseline's.
The patch did not change discovery or the no-op
receipt path; their differences are observed variation, not attributed gains
or regressions.

Do not ship the trial. The focused prelude regression failed before and 67
Go-filtered prelude tests passed with the patch, but adversarial review found
two compatibility problems. A driver found on PATH may be a wrapper and can
reject the expanded `go env` probe or expose identity only via its `version`
banner. Stock Go also allows unknown `GOFLAGS` with `go env` and rejects them
with `go version`; the direct Go 1.27.3 control confirmed status 0 versus 1.
The product patch was removed. The incoming Go resolver and toolchain snapshot
are not part of either executable.

See [metadata](combined-probe-trial/meta.json), [summary](combined-probe-trial/summary.json),
[all trial samples](combined-probe-trial/samples.jsonl), and the
[raw evidence archive](combined-probe-trial/evidence.tar.gz).

## Published shared-runtime baseline

Same pinned `hey` fixture and release build flags, 20 matched samples per
cell. Before is `04f309f4836a599325cc924bf2b306d97687a413`; after is the
published shared baseline `3944091b345d977f61d31f628f0a245d58c8977b`.
Neither includes the separate Go resolver rewrite. Build and discovery both
passed the same behavior and graph checks as the rejected trial.

| Scenario | Before median / p95 | Shared baseline median / p95 | Native Go median / p95 |
| --- | ---: | ---: | ---: |
| Build no-op | 13.4 / 15.1 ms | 14.1 / 14.4 ms | 34.6 / 39.4 ms |
| Warm executable edit | 460.4 / 484.3 ms | 469.9 / 537.3 ms | 244.1 / 268.2 ms |
| Unchanged discovery | 176.8 / 181.9 ms | 181.0 / 187.7 ms | 23.1 / 27.4 ms |
| Discovery after an edit | 165.7 / 173.1 ms | 169.0 / 176.9 ms | 21.3 / 22.7 ms |

The shared changes did not close the measured Go warm-edit or discovery gaps
on this fixture. Both Struo builds beat native Go on the no-op median. This
experiment compares complete binaries rather than isolating a runtime change.
See [metadata](shared-baseline/meta.json), [summary](shared-baseline/summary.json),
[all samples](shared-baseline/samples.jsonl), and the
[raw evidence archive](shared-baseline/evidence.tar.gz).

## Rejected trial: avoid duplicate discovery decoding

Before: `e84417df1e048c61c70fbbe1fa73551ab85c71fe`. After: the same revision
plus `candidate.patch` in the raw archive. These are optimized release builds
with the flags above. Each cell has 20 matched timed observations.

| Scenario | Before median / p95 | Trial median / p95 | Native Go median / p95 |
| --- | ---: | ---: | ---: |
| Build no-op | 12.2 / 12.9 ms | 12.8 / 13.8 ms | 30.0 / 33.6 ms |
| Warm executable edit | 421.1 / 490.1 ms | 424.8 / 457.6 ms | 222.4 / 258.8 ms |
| Unchanged discovery | 176.2 / 184.6 ms | 176.6 / 187.4 ms | 21.5 / 24.4 ms |
| Discovery after an edit | 173.0 / 181.9 ms | 175.9 / 197.5 ms | 22.7 / 26.8 ms |

The focused test confirmed two package-stream decodes and nested-root calls
before the patch and one each after it. All 75 filtered prelude tests passed
with the patch. Adversarial review found no correctness blockers and verified
that the old per-run glob memo already avoids a second filesystem walk. The
alias-shaping path keeps its second decode. No Go probes or checks were removed.

Neither discovery case improved: the matched median deltas were +2.1 ms
unchanged and +2.3 ms after an edit. The product patch was removed. The separate
Go resolver rewrite was not in these binaries. See [metadata](discovery-reuse-trial/meta.json),
[summary](discovery-reuse-trial/summary.json), [all samples](discovery-reuse-trial/samples.jsonl),
and [raw evidence](discovery-reuse-trial/evidence.tar.gz).

## Published baseline with immutable prelude reuse

Twenty matched runs per cell on the same fixture and optimized release flags.
Before: `e84417df1e048c61c70fbbe1fa73551ab85c71fe`. After:
`5452b869e25d2c044d6decf466908031d3797c8e`, which includes immutable built-in
prelude reuse (`3c4f19f5`). This compares published source revisions; it does
not isolate that commit from other intervening changes.

| Scenario | Before median / p95 | Updated baseline median / p95 | Native Go median / p95 |
| --- | ---: | ---: | ---: |
| Build no-op | 12.6 / 13.1 ms | 13.7 / 14.2 ms | 30.6 / 31.9 ms |
| Warm executable edit | 430.2 / 444.0 ms | 431.1 / 442.0 ms | 220.0 / 225.3 ms |
| Unchanged discovery | 167.8 / 171.3 ms | 171.8 / 176.5 ms | 20.4 / 23.2 ms |
| Discovery after an edit | 179.1 / 219.8 ms | 180.3 / 224.2 ms | 21.6 / 35.1 ms |

The updated baseline did not improve median build or discovery wall time in
this fixture. The post-change traces still show three Go driver launches in
discovery and seven on a warm edit. The separate Go resolver rewrite is not in
either binary. See [metadata](prelude-reuse-baseline/meta.json),
[summary](prelude-reuse-baseline/summary.json), [samples](prelude-reuse-baseline/samples.jsonl),
and [raw evidence](prelude-reuse-baseline/evidence.tar.gz).

## Published graph-owned Go resolver baseline

Twenty paired samples per cell from optimized release binaries, before
`5452b869e25d2c044d6decf466908031d3797c8e` and after
`667fb3c5a03e3dbc88f11ef3194fa9ccc215561d`. Reproduce with `--deferred after`.
This option applies the same fixture overlay to all three modes: `go 1.14`
instead of `go 1.13`, plus `## explicit` on both declared vendor modules. This
keeps the new version-aware resolver offline without changing source, vendor
package files, or dependency versions. It settles the deferred discovery graph
with `struo build go` and `struo test` outside the timed loop. Each successful
query must match its own seed graph; the two Struo revisions intentionally
expose different graph records. Every timed build must emit an executable that
prints the exact expected message for its edit or no-op.

| Scenario | Before median / p95 | Published resolver median / p95 | Native Go median / p95 |
| --- | ---: | ---: | ---: |
| Build no-op | 11.8 / 12.1 ms | 60.7 / 61.2 ms | 27.2 / 28.1 ms |
| Warm executable edit | 411.4 / 422.9 ms | 691.9 / 711.0 ms | 207.7 / 215.5 ms |
| Unchanged discovery | 152.5 / 157.1 ms | 372.0 / 376.8 ms | 19.5 / 23.0 ms |
| Read-only query after an edit | 152.6 / 156.0 ms | 335.2 / 337.9 ms (diagnostic) | 19.8 / 21.5 ms |

The published resolver's after-edit query returns the expected structured
`deferred_graph_incomplete` diagnostic, not a refreshed graph. Its timings
are not comparable as successful discovery. Refreshing as part of a build is
included in the warm-edit row. The new resolver launches no Go subprocesses
in the traced no-op and query cases. Its warm-edit trace launches five package
list probes and one build, each with a telemetry child. A separate untimed
`strace -f` of the stale query counted 19,217 calls referencing Go SDK paths
out of 25,116 calls in the `newfstatat,statx,openat,getdents64` trace, mostly
under `src` and `test`. This points to SDK observation costs as a profiling
lead; it does not show how much wall time a safe change would save.

See [metadata](graph-owned-resolver-baseline/meta.json),
[summary](graph-owned-resolver-baseline/summary.json),
[samples](graph-owned-resolver-baseline/samples.jsonl), and
[raw evidence](graph-owned-resolver-baseline/evidence.tar.gz).

## Vendored dependency probe convergence

Twenty paired optimized-release runs on `d3bfe6dcffc47579b4c4a92bcd7d1021345f8ef6`
before and after only the vendored Go probe change. Run the harness with
`--deferred before --deferred after --compare-public-graph --native --runs 20 --trace`.
The seed graphs agree except for internal package probe records; repeated queries
still check the complete graph against their own seed. Each build runs the
executable and checks its exact output. Go 1.27.3, same pinned vendor overlay.

| Scenario | Before median / p95 | After median / p95 | Native Go median / p95 |
| --- | ---: | ---: | ---: |
| Build no-op | 61.4 / 63.4 ms | 61.6 / 63.6 ms | 30.7 / 35.3 ms |
| Warm executable edit | 725.0 / 742.9 ms | 678.6 / 696.3 ms | 218.5 / 226.5 ms |
| Settled discovery | 381.3 / 385.4 ms | 382.4 / 385.7 ms | 22.9 / 24.5 ms |
| Read-only query after an edit | 346.3 / 350.0 ms | 345.2 / 348.9 ms | 22.8 / 24.0 ms |

Warm edits launch three package lists rather than five, with a 6.4% lower
median. The no-op and settled discovery medians were slightly slower. Both
Struo variants return `deferred_graph_incomplete` after an edit, so the last
row does not compare successful discovery. The change does not reach native
parity and does not alter readonly module acquisition.

See [metadata](vendored-probe-convergence/meta.json),
[summary](vendored-probe-convergence/summary.json),
[samples](vendored-probe-convergence/samples.jsonl), and
[raw evidence](vendored-probe-convergence/evidence.tar.gz).

## Rejected trial: suppress Go telemetry sidecars

Same-base optimized release pair at `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d`,
with `candidate.patch` for the trial binary. Twenty paired runs per cell,
with `--deferred before --deferred after --native --runs 20 --trace`.
Both sides prime their separate caches before timing.

| Scenario | Before median / p95 | Trial median / p95 | Native Go median / p95 |
| --- | ---: | ---: | ---: |
| Build no-op | 18.9 / 19.6 ms | 19.3 / 20.2 ms | 32.0 / 33.8 ms |
| Warm executable edit | 602.8 / 617.2 ms | 599.2 / 608.6 ms | 209.6 / 214.6 ms |
| Settled discovery | 329.7 / 333.3 ms | 331.0 / 334.1 ms | 19.4 / 20.5 ms |
| Read-only query after an edit | 292.8 / 296.8 ms | 292.7 / 294.7 ms | 19.1 / 20.1 ms |

Both Struo variants return the expected stale-graph diagnostic in the last
row. The trial eliminated all four traced warm-edit telemetry launches, but
the median gain was only 0.6%. No-op and settled query were slightly slower.
The focused red/green regression exercised the default action environment.

Do not ship: Go 1.27.3's telemetry implementation treats
`GO_TELEMETRY_CHILD=2` as a descendant marker and skips `telemetry.Start`.
Go passes the marker to delegated tools, so review found that the trial
could suppress crash reporting in a custom driver or `-toolexec` wrapper.
The product patch was removed. See [metadata](telemetry-sidecar-trial/meta.json),
[summary](telemetry-sidecar-trial/summary.json), [samples](telemetry-sidecar-trial/samples.jsonl),
and [raw evidence](telemetry-sidecar-trial/evidence.tar.gz).

## Published baseline with selective prelude loading

Before: `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d`. After:
`1acf1903a3bf8775c3a5dcf4903a24586e94e6af`, which includes the embedded export
index (`b1172ab5`) and selective loading of built-in resolver modules
(`75b72043`). These are whole-revision measurements, not an attribution to
either commit. Both are optimized release builds with the flags above, without
the telemetry trial or the separate local host-tree patch. The run used
`--deferred before --deferred after --native --runs 20 --trace`.

| Scenario | Before median / p95 | Updated median / p95 | Native Go median / p95 | Updated wins vs before / Go |
| --- | ---: | ---: | ---: | ---: |
| Build no-op | 20.8 / 24.5 ms | 21.3 / 22.8 ms | 35.4 / 37.8 ms | 8 / 20 |
| Warm executable edit | 748.6 / 800.5 ms | 520.7 / 608.1 ms | 263.0 / 318.2 ms | 20 / 0 |
| Settled discovery | 351.3 / 381.5 ms | 173.0 / 187.6 ms | 23.2 / 25.0 ms | 20 / n/a |
| Read-only query after an edit | 309.8 / 315.0 ms | 133.4 / 137.6 ms | 21.6 / 23.5 ms | 20 / n/a |

Each wins count is out of 20 matched runs. In discovery, native Go reports
the package graph; Struo returns a settled target graph or, after an edit,
reports `deferred_graph_incomplete`. Native discovery timings are reference
points, not same-operation comparisons. A Struo no-op uses its build receipt;
native Go starts the driver and probes tool versions. Both Struo binaries
still launch three package lists and one build during a warm edit, and
neither launches Go during the traced settled query.

Separate, untimed filesystem traces on the updated binary used
`strace --seccomp-bpf -f -ttt -T` with `execve`, `execveat`, `exit_group`,
`newfstatat`, `statx`, `openat`, and `getdents64`. The settled query matched the
seed graph and showed 38,308 trace lines naming paths under the Go SDK root,
all on Struo's main thread (29,552 in `src`, 8,332 in `test`). The verified warm
edit showed 19,173 such lines on Struo's main thread. These are line counts, not
untraced time attribution. No SDK identity checks were relaxed. Batching the
build-only lists remains a candidate only if it preserves each target's
package closure and doesn't impose whole-workspace dependency work or
unrelated package errors on a narrow build.

See [metadata](selective-prelude-baseline/meta.json),
[summary](selective-prelude-baseline/summary.json),
[all paired samples](selective-prelude-baseline/samples.jsonl), and the
[raw evidence](selective-prelude-baseline/evidence.tar.gz), including
the filesystem traces and verified executable output.
