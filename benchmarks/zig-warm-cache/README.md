# Zig local cache freshness benchmark

This Linux fixture compares `zig build` with Struo before and after the local
scratch policy. Both build three independent native binaries using Zig 0.16.0,
LLVM, Debug optimization and explicit stripping. No variant generates docs.
The Struo group allows concurrent actions rather than walking independent CLI
roots sequentially. This is a synthetic build, not Zig project-wide parity.

## Reproduce

The Struo control for the initial rounds is commit
`1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`. The patches under `results/`
identify the exact changes applied to that tree for each candidate. Build each
tool with the pinned Rust 1.99.0 release
profile (`CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0 mise exec -- cargo
build --locked --release -p struo-cli --bin struo`), save the executables at
distinct paths, and run on an otherwise idle machine:

```sh
python3 benchmarks/zig-warm-cache/run.py \
  /path/to/baseline/struo /path/to/candidate/struo "$(mise which zig)" /tmp/zig-results
```

The three modes have independent live workspaces, homes, and caches. Seeds are
recorded but excluded from warm statistics. Each round rotates the execution
order and times a no-op followed by the same semantic edit in each workspace.
The harness runs all three binaries after every measurement and records their
exit codes, SHA-256 digests, and the matching source digest. The timer covers
the build subprocess, not editing or checking the outputs. No network or disk
cache shaping is applied. The Struo change tracker is on, with a local CAS,
three CPU slots and a 2 GiB memory budget. Native Zig uses `-j3`; this limits
native build jobs, not every compiler thread.

Each cell has 20 observations. The reported p95 is exploratory nearest rank.
Per-variant `meta.json` records fixture and executable SHA-256 hashes and exact
commands; `samples.jsonl` retains every timing and correctness result, including
losses. The gzip archives retain raw stdout, stderr and Struo session logs.

## Safety controls

The native compiler's Zig 0.16.0 [ZIR reader](https://codeberg.org/ziglang/zig/src/tag/0.16.0/src/Zcu/PerThread.zig#L774)
compares inode, mtime and size. Its ordinary project sources use local ZIR,
while the SDK and global-cache paths use global ZIR. A same-inode, same-size
edit with restored mtime produced a stale executable, including stale content
restored from Struo's CAS. Clearing just the native local cache made Zig read
the changed bytes; clearing just the global cache did not. The regression and
review counterexamples are retained under `checks/`.

Zig's [CLI compilation mode](https://codeberg.org/ziglang/zig/src/tag/0.16.0/src/main.zig#L3537)
does not disable its ZIR cache merely because the binary output is explicit.
[rules_zig v0.16.0](https://github.com/hermeticbuild/rules_zig/blob/63c52c43d11ada805da99028725ec4fb3857ac2c/zig/private/common/zig_build.bzl#L478-L489)
points both Zig cache variables to the configured toolchain cache; it is not
evidence that mutable, in-place workspace source metadata is sufficient for
Struo. The upstream Zig source archive was verified against SHA-256
`43186959edc87d5c7a1be7b7d2a25efffd22ce5807c7af99067f86f99641bfdf`.

Two ideas were rejected. A direct Zig probe combining compile and docs changed
the contents of the generated documentation archive, so those actions remain
separate. The `rejected-sharing` candidate cut initial aggregate Zig global
cache bytes from 125,262,849 to 41,754,341 but did not improve the warm median;
cross-target sharing also let custom Zig library inputs reuse stale global ZIR.
The `fresh-local` candidate addressed that issue but still used a non-flat
scratch path and mishandled global-only cache overrides. Its measurements are
retained as diagnostic results, not used as measurements of the final variant.

| Candidate | Scenario | Control median / p95 | Candidate median / p95 | Native median / p95 |
| --- | --- | ---: | ---: | ---: |
| Rejected sharing | No-op | 35.84 / 41.60 ms | 36.16 / 43.02 ms | 19.05 / 22.34 ms |
| Rejected sharing | Semantic edit | 507.70 / 592.81 ms | 508.36 / 563.62 ms | 484.19 / 579.29 ms |
| Fresh local, before review fixes | No-op | 36.40 / 48.75 ms | 36.76 / 45.00 ms | 20.11 / 25.47 ms |
| Fresh local, before review fixes | Semantic edit | 533.62 / 663.72 ms | 527.45 / 634.95 ms | 502.99 / 560.15 ms |
| Argument handling, before confinement | No-op | 38.61 / 50.41 ms | 37.49 / 61.44 ms | 20.58 / 29.28 ms |
| Argument handling, before confinement | Semantic edit | 537.13 / 712.80 ms | 543.45 / 657.81 ms | 502.52 / 618.45 ms |
| Symlink confinement, before mount handling | No-op | 40.79 / 50.02 ms | 41.92 / 59.00 ms | 22.47 / 27.07 ms |
| Symlink confinement, before mount handling | Semantic edit | 552.26 / 705.36 ms | 567.35 / 764.61 ms | 525.00 / 581.04 ms |
| Published shared baseline, no Zig patch | No-op | 37.96 / 42.64 ms | 39.21 / 45.92 ms | 21.00 / 24.58 ms |
| Published shared baseline, no Zig patch | Semantic edit | 588.54 / 618.72 ms | 570.52 / 616.01 ms | 545.45 / 589.42 ms |
| Immutable-prelude baseline, no Zig patch | No-op | 29.51 / 31.36 ms | 30.81 / 33.08 ms | 16.22 / 17.54 ms |
| Immutable-prelude baseline, no Zig patch | Semantic edit | 455.54 / 473.74 ms | 457.70 / 464.44 ms | 439.24 / 451.76 ms |
| Receipt replay and fresh cache diagnostic | No-op | 30.16 / 31.79 ms | 8.08 / 9.09 ms | 16.42 / 17.14 ms |
| Receipt replay and fresh cache diagnostic | Semantic edit | 452.05 / 473.22 ms | 458.11 / 469.44 ms | 437.70 / 452.93 ms |
| Combined-resolver baseline, no Zig patch | No-op | 31.79 / 41.71 ms | 94.26 / 100.95 ms | 16.63 / 21.00 ms |
| Combined-resolver baseline, no Zig patch | Semantic edit | 468.28 / 633.64 ms | 521.05 / 543.26 ms | 439.30 / 469.83 ms |

The intermediate `reviewed` and `confined` runs use release builds and were
not shipped. A test with a symlinked scratch parent failed before confinement
and passed after it. A second test showed that symlink confinement alone did
not protect a same-filesystem bind mount: the external sentinel was deleted
before removal failed. `checks/bind-mount.sh` reproduces that result inside a
private Linux user and mount namespace. Neither intermediate variant reached
native no-op or semantic-edit performance.

`results/shared-baseline/` compares the initial control to unmodified release
commit `8db301785682efc11a4be4225fedcca667336259`, which includes the published
shared orchestration changes. All 20 shared-baseline no-ops rejected the
receipt with `no declared outputs`; all 20 semantic edits rejected on source
changes. The tracked Zig group and native SwiftPM package regressions under
`checks/` both reproduced the receipt miss while still restoring missing
child outputs.

`results/prelude-baseline/` compares the unmodified shared release control
`8db301785682efc11a4be4225fedcca667336259` against unmodified release
`5452b869e25d2c044d6decf466908031d3797c8e`, which includes immutable prelude
reuse. All 20 no-ops still reject the actionless-root receipt for `no declared
outputs`; all 20 edits reject on source changes.

`results/replay/` uses the same shared release control and applies
`results/replay-code.patch.gz` to `e84417df1e048c61c70fbbe1fa73551ab85c71fe`.
All 20 warm no-ops hit the receipt; all 20 edits rejected it on source change.
The candidate combines two changes and has unresolved review findings. It is
diagnostic evidence, not a release result; the edit median still loses to
both the paired Struo control and native Zig.

`results/combined-baseline/` compares unmodified `5452b869e25d2c044d6decf466908031d3797c8e`
and `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d`, both release builds. Both
rejected the receipt on all 20 no-ops for `no declared outputs` and on all
20 semantic edits for `source change`.

`results/rebased-baseline/` pairs that same combined release against an
unmodified `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d` release and native Zig
0.16.0. Each cell has 20 samples (median / exploratory p95):

| Scenario | Combined control | Rebased control | Native |
| --- | ---: | ---: | ---: |
| No-op | 99.23 / 101.42 ms | 100.18 / 102.65 ms | 19.42 / 20.85 ms |
| Semantic edit | 560.55 / 568.77 ms | 558.63 / 573.64 ms | 473.30 / 481.37 ms |

All 123 builds, including seeds, produced the expected exit codes from all
three independently built binaries. In session `01a22754-4fc1-75b1-bd76-07ef2f28dc8d`,
the receipt missed at +1.29 ms, cached prelude schemas were available at
+20.45 ms, the derived graph was reused at +81.78 ms, and the session ended
at +97.74 ms. This locates the time in one trace without attributing it to a
particular implementation. The fresh wrapper check also passed on this release.

### Built-in export index diagnostic

`results/export-index-profile/` pairs unmodified `e54b6bfe` with the same
release plus one duration probe in the fallback export index and native Zig
0.16.0. On the five no-ops, the fallback index took 43.21–44.06 ms
(43.42 ms median); the instrumented build took 90.83 ms median end to end,
versus 90.56 ms for the uninstrumented control and 16.22 ms for native Zig.
The probe measures indexing built-in Starlark exports, not decoding the
saved graph. It does not measure the savings of eliminating that work. This
five-round diagnostic does not establish p95; the full 20-round comparison
above remains the release baseline. The diagnostic retains the exact patch,
individual durations, build samples, and raw logs.

`results/export-index/` compares the same unmodified release against the
reviewed build-time index patch on `e54b6bfe` and native Zig 0.16.0, with
20 measured rounds per cell. The output checks passed on all 123 builds,
including seeds. Median / exploratory p95:

| Scenario | Struo control | Struo with embedded index | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 90.53 / 95.46 ms | 51.12 / 52.58 ms | 15.97 / 17.54 ms |
| Semantic edit | 498.14 / 506.29 ms | 460.19 / 466.06 ms | 419.22 / 425.74 ms |

The candidate was faster than the paired Struo control, not native Zig.
It keeps parser fallback for builds that do not run the Cargo build script
and for built-in entries whose source bytes do not match the generated index.
It does not change workspace module loading, receipts, or native membership
validation. The raw logs, exact patch, and fresh-wrapper check are retained.

`results/combined-startup/` pairs the benchmarked export-index release above
against unmodified `1acf1903a3bf8775c3a5dcf4903a24586e94e6af`, which also
includes selective built-in resolver loading, and native Zig 0.16.0.
Median / exploratory p95 over 20 paired rounds:

| Scenario | Export-index control | Combined main | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 53.42 / 55.02 ms | 54.09 / 55.13 ms | 17.30 / 18.54 ms |
| Semantic edit | 474.53 / 481.36 ms | 475.28 / 486.38 ms | 432.58 / 438.02 ms |

All 123 builds including seeds validated the outputs. Across the 20 combined
no-op traces, median markers from session start were: receipt miss +0.97 ms,
cached schemas +16.54 ms, derived graph reuse +34.03 ms, target analysis start
+34.34 ms, and session end +49.89 ms. These are elapsed markers, not isolated
stage costs. The schema cache record for this fixture was 1,405,641 bytes.

`results/schema-reader/` keeps the same `1acf1903` control and changes only
cached prelude schema decoding. The candidate reads exactly the checked file
size into a bounded buffer before decoding. Short reads, extra bytes and
malformed JSON miss the cache; keying and reevaluation are unchanged.

| Scenario | Combined main | Exact-size reader | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 52.28 / 54.78 ms | 50.26 / 52.63 ms | 16.87 / 18.51 ms |
| Semantic edit | 471.47 / 489.31 ms | 470.19 / 487.44 ms | 429.73 / 452.32 ms |

Each cell has 20 samples (median / exploratory p95). All 123 builds including
seeds validated their outputs. The candidate won 18 of 20 no-op pairs and
14 of 20 edit pairs against Struo; the median paired ratios were 0.959 and
0.996. Across the 40 measured builds per Struo binary, the median elapsed
time from session start to the schema cache-hit marker fell from 16.37 ms
to 14.37 ms. The result supports a small no-op gain, not a meaningful edit
gain or native parity.

### Release phase breakdown

`results/phase-baseline-02080483/` measures unmodified release commit
`020804838b54683532348bf41c9ea75c15416296` against native Zig 0.16.0 and the
previously benchmarked schema-reader candidate. All 123 builds validated.
On this repeat, Struo main took 52.71 / 56.04 ms for no-ops and
478.00 / 513.65 ms for edits, versus native's 17.68 / 20.81 ms and
437.68 / 466.32 ms (median / exploratory p95, 20 samples per cell).

| Warm no-op interval | Median |
| --- | ---: |
| Outside the session log markers | 4.42 ms |
| Session start to receipt validation | 1.00 ms |
| Receipt validation to cached schema marker | 13.71 ms |
| Cached schema marker to derived graph reuse | 17.93 ms |
| Graph reuse to analysis start | 0.32 ms |
| Analysis start to session finish | 15.06 ms |

These are consecutive marker intervals, not isolated costs; their medians
are computed independently. In particular, the 17.93 ms interval includes
remaining workspace loading, analysis-prelude compilation and graph-reuse
validation. The no-op had no Zig compile action, but a separate `execve`
diagnostic confirmed that it still runs `zig version`.

For edits, the median window from first Zig action spawn to last Zig action
completion was 423.93 ms. The three compiler actions overlapped, so summing
their durations would overstate elapsed compiler time. The median wall time
outside that window was 55.58 ms, including startup, graph and target analysis,
the tool probe, output handling and shutdown. Within the compiler window,
Struo's three actions together took 15.64 ms less than the full native command
at the paired median; that is not a comparison of compiler-only timings.
The median paired end-to-end edit gap was 38.75 ms. `phases.py` reconstructs
the intervals and differences from the retained samples and session logs.

`results/source-split-02080483/` compares that release with the same code
plus the source split. Compile-only analysis no longer loads Zig package
resolution or the ZON manifest editor. The package and update paths still
select their dependencies. In 20 paired rounds, all 123 builds validated:

| Scenario | Struo control | Source split | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 49.22 / 50.49 ms | 44.93 / 46.76 ms | 15.69 / 16.94 ms |
| Semantic edit | 457.70 / 464.94 ms | 453.74 / 462.35 ms | 416.88 / 427.61 ms |

The split won 20 of 20 no-op and 14 of 20 edit pairs, with median paired
ratios of 0.909 and 0.992. The no-op schema-to-graph-reuse interval fell from
16.57 to 12.83 ms. On edits, time outside the compiler window fell from
52.39 to 47.14 ms, while compiler-window medians were essentially unchanged
(405.83 / 405.98 ms). Native remained faster in both scenarios. This paired
comparison does not include the later Linux host-command wait change.

`results/main-d03b6cc5/` compares the benchmarked source-split binary to
unmodified release commit `d03b6cc53e5a4b1c0cf15f90bd2d5839017446fa`, which
also includes the Linux host-command wait change. All 123 builds validated.
Median / exploratory p95 over 20 paired rounds:

| Scenario | Previous source split | Main with faster host wait | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 44.33 / 46.99 ms | 37.44 / 40.43 ms | 15.99 / 17.21 ms |
| Semantic edit | 457.74 / 461.85 ms | 447.47 / 461.12 ms | 422.43 / 443.86 ms |

The paired gaps to native were 21.80 ms for no-ops and 27.39 ms for edits.
Main spent 13.40 ms from receipt validation to the schema cache hit, 13.13 ms
from there to graph reuse, and 6.02 ms from analysis start to session finish.
On edits, 39.95 ms of build wall time fell outside the 407.86 ms compiler
window. This comparison includes all intervening main changes, not just the
host-command wait change.

`results/schema-dedup-d03b6cc5/` isolates the new schema-cache format on the
same commit. Identical built-in and merged schemas are decoded once; overrides
remain inline. All 123 builds validated over the 20 paired rounds.

| Scenario | Struo control | Deduplicated schema cache | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 37.75 / 39.81 ms | 36.75 / 38.82 ms | 16.15 / 17.01 ms |
| Semantic edit | 450.33 / 462.19 ms | 448.96 / 459.03 ms | 423.96 / 434.29 ms |

The candidate won 18 of 20 no-op pairs and 12 of 20 edit pairs. The no-op
receipt-to-schema-hit median fell from 13.64 to 12.82 ms. Edit wall time
outside the compiler window fell from 39.86 to 39.16 ms. The result supports
a small no-op improvement, not a clear editing improvement or native parity.

`results/main-a6e7b95c/` reruns the release baseline at
`a6e7b95c4b7763d7478ba894cc18363fedf574b8`. Main measured 35.88 / 36.83 ms
for no-ops and 444.85 / 454.90 ms for edits, against native Zig's
15.28 / 16.23 ms and 417.46 / 424.78 ms. On no-ops, receipt to cached schema
took 12.43 ms, schema hit to graph reuse 12.80 ms, and analysis to finish
5.91 ms. Edits spent 37.98 ms outside the compiler window.

`results/schema-hash-a6e7b95c/` isolates switching the private schema cache
filename hash from SHA-256 to BLAKE3. The full source and executable identity
remain keyed; old records miss once, and the record format is unchanged.

| Scenario | Struo control | BLAKE3 schema key | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 36.36 / 37.05 ms | 35.30 / 36.94 ms | 15.89 / 16.72 ms |
| Semantic edit | 444.36 / 452.58 ms | 442.19 / 445.70 ms | 416.53 / 422.83 ms |

Results are median / exploratory p95 over 20 paired rounds per run; all 123
builds per run validated. The candidate won 16 no-op and 15 edit pairs.
Receipt to schema hit fell from 12.51 to 11.34 ms on no-ops; edit time
outside the compiler window fell from 38.59 to 37.47 ms. The paired gaps
to native were still 19.23 ms and 23.41 ms, respectively.

`results/main-6d8a4c66/` reruns the comparison with the published schema-key
commit `6d8a4c66ace706a171664ecc30fcff94a99514fb` after rebasing. Published main
measured 34.98 / 36.47 ms for no-ops and 440.31 / 443.42 ms for edits, versus
native's 15.37 / 16.25 ms and 416.21 / 429.70 ms (median / exploratory p95).
The two largest no-op intervals were receipt validation to schema hit
(11.19 ms) and schema hit to graph reuse (12.67 ms). Edits spent 38.22 ms
outside the compiler window. All 123 builds validated. The other Struo
binary is the earlier BLAKE3 candidate, not a SHA-256 control.

`results/main-d9fadb99/` compares release builds of that same schema-key
commit and `d9fadb99fd04a68c234c87d8a3975cc7a93839f6`, the next measured main.
Both were built locally with the release command above, with
`CARGO_BUILD_JOBS=2` and a separate `CARGO_TARGET_DIR`. The current-main
build's only worktree changes were uncommitted benchmark evidence. The Zig
target and schema-key implementation were identical at the two revisions.

| Scenario | Struo `6d8a4c66` | Struo `d9fadb99` | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 34.88 / 35.81 ms | 34.98 / 35.66 ms | 15.64 / 16.36 ms |
| Semantic edit | 442.06 / 455.27 ms | 442.36 / 450.46 ms | 416.62 / 423.84 ms |

All 123 builds validated. Figures are median / exploratory nearest-rank p95
over 20 paired rounds. Latest main won 8 no-op and 11 edit pairs against
the older Struo build, and none against native. Its paired median gaps to
native were 19.23 ms and 25.24 ms. The two largest no-op intervals were
receipt validation to schema hit (11.29 ms) and schema hit to derived graph
reuse (12.77 ms). Edits spent 37.23 ms outside the compiler window.

A [separate syscall trace excerpt](results/main-6d8a4c66/schema-io.txt),
excluded from all timed samples, showed 10.1 ms from the last workspace
module read before schema open and 2.45 ms from open to the cache-hit log.
The record was 716,211 bytes and there was no executable-content fallback
read. This separates the intervals without isolating their CPU work.

### Compiler job limit diagnostic

`results/jobs-f084daf9/` uses the same release executable from
`f084daf9fbf00f8e283e763548dc8e2e5508da36` for both Struo modes. Build it
with the release command above, pass it in both binary positions, and add
`--candidate-jobs 1`. Only the candidate manifest adds `zigopt = ["-j1"]`
to each target. The native command remains `zig build -j3`.

| Scenario | Struo default | Struo `zigopt = ["-j1"]` | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 34.88 / 37.15 ms | 34.76 / 36.12 ms | 15.48 / 17.29 ms |
| Semantic edit | 441.14 / 452.06 ms | 427.73 / 433.95 ms | 417.58 / 434.31 ms |

Median / exploratory nearest-rank p95, 20 paired rounds. All 123 builds
passed fixture checks, and corresponding executable hashes matched across
modes. The opt-in won 20/20 edit pairs against Struo default and 2/20 against
native, with a median paired gap to native of 8.93 ms. It won 10/20 no-op
pairs against Struo default and none against native.

The median edit compiler window fell from 403.50 to 389.66 ms. Time outside
that window was 37.50 vs 38.15 ms. For the default run, the two shared
schema/graph intervals were 11.21 and 12.96 ms, analysis to first spawn was
4.07 ms, and last compiler exit to completion was 3.75 ms. The edit logs show
cache misses, not artifact restores. The miss path still checks for a result
again after acquiring the action lock to allow a concurrent producer to win.

Native Zig's `std.Build.Step.Compile` passes shared cache roots and
`--listen=-` to compilation children; the parent `-j3` limits build jobs.
Struo invokes the compiler directly, with explicit outputs and per-target
cache roots. The direct invocation resembles rules_zig's `build-exe` action,
although rules_zig uses toolchain-provided cache roots and declared validation
inputs. Neither reference justifies changing Struo's cache authority.

The retained `rejected-default.patch` is an **unshipped** proposal, not the
variant timed above. Its new ShellSpec failed against the unchanged build
because the compiler invocation had no `-j1`. Adversarial review found that
injecting the flag would override a configured wrapper's earlier job setting,
would not cap tool subprocesses, and would remove real compiler/linker
overlap for large individual targets. The existing opt-in lets projects
choose the tradeoff without changing compiler or wrapper defaults.

### Re-measurement after the shared prelude lookup change

`results/lookup-f20c31eb/` pairs release `f084daf9` with `e26acc35`, which
includes the shared prelude lookup change `f20c31eb`. No Zig settings differ.
`results/lookup-jobs-e26acc35/` then uses the same `e26acc35` executable in
both Struo modes and adds `--candidate-jobs 1`. Build the releases with the
command above. Compare within each run, not across runs.

| Run | Scenario | Struo control | Struo candidate | Native Zig |
| --- | --- | ---: | ---: | ---: |
| Shared lookup | No-op | 35.99 / 37.28 ms | 27.70 / 28.97 ms | 16.57 / 17.69 ms |
| Shared lookup | Semantic edit | 446.30 / 451.88 ms | 440.47 / 445.08 ms | 419.14 / 429.16 ms |
| Compiler opt-in | No-op | 27.09 / 28.02 ms | 27.18 / 27.94 ms | 15.62 / 16.89 ms |
| Compiler opt-in | Semantic edit | 434.32 / 438.77 ms | 419.62 / 432.00 ms | 416.44 / 428.56 ms |

Median / exploratory nearest-rank p95, 20 paired rounds per run. All 123
builds in each run passed the fixture checks; corresponding output hashes
matched across modes. The lookup run won 20 no-op and 18 edit pairs against
the older Struo build and none against native. Median no-op intervals fell
from 11.60 to 6.29 ms (receipt to schema hit) and 13.08 to 10.18 ms (schema hit
to derived graph reuse). Edit time outside the compiler window fell from
37.62 to 29.94 ms.

After the lookup change, the compiler opt-in won 19 edit pairs against stock
Struo and six against native. Its edit compiler window fell from 405.53 to
389.33 ms. Its remaining median paired edit gap to native was 4.07 ms. It won
10 no-op pairs against stock and none against native. Neither scenario
establishes native parity, and no production compiler defaults changed.

### Response-file freshness fix

The ordinary three-target fixture has no response files. In
`results/response-d57cb8ca/`, the release with the response-file fix applied
to `d57cb8ca` measured 27.05 / 29.42 ms for no-ops and 438.81 / 441.83 ms for
edits, against native's 16.73 / 17.86 ms and 421.13 / 429.75 ms (median /
exploratory nearest-rank p95, 20 rounds). The older `e26acc35` release
measured 27.97 / 28.71 ms and 437.79 / 445.03 ms; there is an intervening
shared glob change, so this comparison does not isolate the fix's cost.
All 123 builds passed fixture checks and corresponding output hashes matched.

The separate real-Zig regression checks change an undeclared response file
after a successful build, leaving the binary in place in one case and
deleting the generated bindings in the other. The old release hit the cache
in both cases; the fix let Zig report the invalid replacement option.
An ordinary stripped LLVM target still restored its removed output.

### What happens between a schema hit and derived graph reuse

[`results/attribution-27fc5acc/`](results/attribution-27fc5acc/) pairs release
`e26acc350dbdb2ce7558ace48b0a7e07b72dbfdb` with release-profile
`27fc5acc62075e624a6c910accce0e7c4a95fc33` plus the retained timing-only
`instrumentation.patch`, and native Zig 0.16.0. It ran on 16 visible AMD EPYC
CPUs with 7.8 GiB visible RAM. Build and run as above, applying the patch to
the candidate before building. This is a diagnostic across different
revisions, not an isolated speedup or instrumentation-overhead comparison.

| Scenario | Older Struo | Instrumented Struo | Native Zig |
| --- | ---: | ---: | ---: |
| No-op | 26.68 / 27.98 ms | 25.84 / 27.10 ms | 16.04 / 17.16 ms |
| Semantic edit | 433.31 / 442.32 ms | 434.92 / 440.71 ms | 415.26 / 427.03 ms |

Median / exploratory nearest-rank p95, 20 paired rounds. All 123 builds
passed, with matching hashes and exit codes across all three modes.
Instrumented Struo won 18 no-op pairs and five edit pairs against the older
Struo. Neither Struo revision won a pair against native Zig.

| Instrumented interval | No-op median | Edit median |
| --- | ---: | ---: |
| Schema hit to workspace targets ready | 4.755 ms | 4.731 ms |
| Selected analysis source composition | 0.086 ms | 0.087 ms |
| Compile selected analysis prelude, including schema extraction and freeze | 4.604 ms | 4.628 ms |
| Open analysis memo and obtain executable identity | 0.015 ms | 0.018 ms |
| Construct resolution key | 0.051 ms | 0.051 ms |
| Read and validate cached resolution | 0.321 ms | 0.320 ms |
| Schema hit to derived-graph reuse, total | 9.907 ms | 9.951 ms |

The 113,083-byte selected prelude includes Zig, common code, coverage and a
workspace module. The trace identifies eager compilation, not the exclusive
cost of `zig.star`; it does not separate Zig code from generic globals,
schema extraction and freezing. About half the interval is in workspace
target loading after the schema hit. This run does not measure how much
a smaller Zig module would save. The instrumentation patch adds only tracing;
the comparison does not justify weakening fresh probes or resolution validation.

Regenerate the interval results from the retained session archive:

```sh
run=benchmarks/zig-warm-cache/results/attribution-27fc5acc
python3 benchmarks/zig-warm-cache/phases.py "$run" > "$run/phases.json"
python3 "$run/intervals.py" "$run" > "$run/intervals.json"
```

### Workspace schema lookup: attribution and rejected prototypes

[`results/workspace-attribution-27fc5acc/`](results/workspace-attribution-27fc5acc/)
uses the same `27fc5acc62075e624a6c910accce0e7c4a95fc33` release profile in both
Struo binaries. The control has `control-instrumentation.patch`; the detailed
binary uses `detail-instrumentation.patch` instead, which includes the control
markers. It compares those binaries with the same Zig 0.16.0 fixture, commands,
memory limit and local caches described above. All 123 runs matched executable
hashes and expected exit codes. The detailed trace did not run a Zig-specific
resolver in workspace target loading.

| Consecutive marker interval | No-op median | Edit median |
| --- | ---: | ---: |
| Built-in schema clone | 0.785 ms | 0.794 ms |
| Workspace module schema collection | 2.686 ms | 2.672 ms |
| Schema assembly after module collection | 0.099 ms | 0.095 ms |
| Resolver-kind collection and native schema lookup | 0.647 ms | 0.652 ms |
| Native marker scan, seed synthesis and merge | 0.109 ms | 0.109 ms |
| Loading validation | 0.173 ms | 0.172 ms |
| Return and drop | 0.225 ms | 0.225 ms |
| Schema hit to workspace targets ready, total | 4.745 ms | 4.714 ms |

The control medians for the total were 4.781 and 4.771 ms. The median paired
differences (detail minus control) were −0.060 ms and −0.059 ms, with both
ranges crossing zero. The intervals include work inside each marker pair and
their logging overhead. These data attribute time; they do not estimate a
performance gain or isolate instrumentation overhead. The retained phase JSON
comes from `phases.py`, once for each Struo mode, and the stage JSON comes from
running `python3 <run>/intervals.py <run>` on those files and raw sessions.

The uninstrumented prototypes below were paired against the same
`ab3e48de8b85f7142507ca50497d147409201137` release. Each run has 20 warm pairs
per scenario plus seeds, with exact patches, binary hashes and all samples.
No production change from these trials shipped.

| Prototype | Scenario | Struo control | Struo prototype | Native Zig |
| --- | --- | ---: | ---: | ---: |
| [Reuse module reads and exports](results/workspace-snapshot-rejected-ab3e48de/) | No-op | 26.76 / 28.47 ms | 25.37 / 25.85 ms | 15.66 / 17.26 ms |
| | Semantic edit | 438.31 / 444.44 ms | 436.21 / 444.03 ms | 420.10 / 431.29 ms |
| [Also check freshness on native schema error](results/workspace-snapshot-retry-rejected-ab3e48de/) | No-op | 27.52 / 28.85 ms | 26.96 / 28.58 ms | 15.56 / 17.27 ms |
| | Semantic edit | 443.49 / 450.93 ms | 442.93 / 455.25 ms | 423.05 / 432.10 ms |
| [Reuse exports only](results/workspace-exports-rejected-ab3e48de/) | No-op | 27.21 / 29.33 ms | 25.93 / 27.45 ms | 16.00 / 17.63 ms |
| | Semantic edit | 442.56 / 449.47 ms | 441.53 / 448.93 ms | 426.21 / 436.83 ms |

Median / exploratory nearest-rank p95. All 123 builds in each run had matching
hashes and exit codes. The final prototype passed all 16 workspace unit tests.
An adversarial review found that the
first prototype could report an old unknown-kind error instead of telling the
caller to retry after a module edit. A test-only injection made that case
fail through the real loader; the second prototype passed it. The second
still changed behavior for edits before per-file schema evaluation and for
schema-only callers. Reusing only the existing exports handle preserved those
reads, but review identified another error-precedence change: if an old
native project declaration exhausts the discovery budget after the user has
removed it from disk, the prototype can return the budget error before final
validation. The baseline detects the module edit on its native-schema read.
This is not a stale successful build, but the small possible gain does not
justify more error-path machinery to preserve the retry diagnostic.

### Why the receipt candidate was held back

Review found that the candidate validates analysis observations but does not
prove watcher coverage for every transitive action input. A declared input
below a workspace symlink can read a file outside the workspace. The normal
action path rehashes it; the watcher does not follow the link. If only the
external file changes, the candidate can accept the old output even though
its digest still matches the receipt. Review also found a race when an output
changes after its digest check but before the remaining outputs are checked.
A future candidate needs complete action-input coverage (or fresh digest
checks where coverage is missing) and a watcher barrier after output checks.

Zig compile targets currently record a fresh `zig version` probe. Zig 0.16.0
prints its compiled-in version, but Struo can select a wrapper rather than
that binary. An end-to-end test changes only a wrapper's external version
file after a successful cached build and requires the next build to reject
the old pin. `host_cached_command` keyed only on the executable cannot
preserve that check. In contrast, rules_zig validates managed SDKs with a
declared tool dependency and makes the validation output an input to later
actions. That does not make arbitrary local Zig wrappers hermetic.
