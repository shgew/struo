# Direct C/C++ archive reuse

**Fixture correction:** The historical full-tree runs below also triggered
Struo's CMake discovery on warm edits. They are retained for the archive
experiment, not as direct C versus Ninja timing evidence. Use the isolated
release run at the end of this report for that comparison.

This measures a mixed `c_library`: the 15 production C translation units
from zlib 1.3.1 and its C++ iostream adapter, pinned to
`51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf`. The candidate opts in to
`deterministic_archive`. The baseline and candidate use the same Struo
bootstrap profile, C/C++ flags, compilers and GNU archiver. A plain Ninja
1.13.2 graph compiles the same sources with the same flags and creates the
same archive, including member order. It uses ordinary timestamp-based
edges, not content-aware compile wrappers. This is a Linux local-cache
experiment, not a comparison against a separately tuned Ninja graph.

## Results

20 alternating/rotating rounds per scenario, one successful observation per
mode in each round. Values are milliseconds, median / exploratory nearest-rank
p95. Seeds, executable checks, and separate process traces are excluded.

| Scenario | Baseline Struo | Opt-in Struo | Ninja |
| --- | ---: | ---: | ---: |
| No change | 5.61 / 6.04 | 5.65 / 6.28 | 0.90 / 1.07 |
| C++ comment edit | 255.89 / 266.65 | 249.45 / 258.15 | 200.25 / 213.09 |
| C semantic edit | 217.86 / 227.74 | 218.69 / 233.71 | 26.32 / 27.34 |

The candidate ran `ar` on none of the 20 C++ comment edits, versus every
one on the baseline and Ninja. All three compiled exactly one unit. The
archive and adapter object stayed byte-identical. The 2.5% lower Struo
median is specific to that lane; the other two lanes did not improve. All
three candidate medians and p95s are slower than Ninja's. Twenty rounds
are not sufficient to claim parity or statistical equivalence. The mixed
graph still needs both compilers, so this does not time compiler probe
elimination. A separate cold C++-only process trace shows that the candidate
does not launch `cc --version` and still compiles and archives the object.

Every timed build is followed by an untimed link and executable probe. The
probe round-trips C++ stream data through zlib and checks the expected C
`zError` return value, including after same-length semantic edits. It writes
outside the watched workspace so it does not invalidate the no-op receipt.
The harness also checks the corresponding source hashes and identical
archive hashes across modes, and requires the expected compilation and
archive counts for every sample. The three modes keep separate live
workspaces, homes and caches. `ar crs` passed a determinism preflight with
identical object bytes and different mtimes.

## Source reference

- [zlib's native Makefile](https://github.com/madler/zlib/blob/51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf/Makefile.in) identifies the C units in its static library. The experiment adds the pinned iostream adapter to exercise direct C++ compilation too.
- [Ninja's output dirtiness implementation](https://github.com/ninja-build/ninja/blob/3441b633c2fe2c494e958780ba0f4227b1327634/src/graph.cc#L278-L354) checks missing outputs, input mtimes, and the recorded command hash. Its [restat path](https://github.com/ninja-build/ninja/blob/3441b633c2fe2c494e958780ba0f4227b1327634/src/build.cc#L918-L947) can prune later work when a command leaves an output mtime unchanged.
- [Buck2's C++ archive rule](https://github.com/facebook/buck2/blob/0f967e6b3c0086d8fcfc9a7da2589bc4380d2428/prelude/cxx/archive.bzl#L78-L114) uses explicit object arguments and handles determinism differently across archivers. Struo's corresponding reuse is opt-in, so a wrapper, platform tool, or user-selected archiver is not inferred to have that contract.

## Reproduce the historical fixture

Build the two Struo revisions with `mise exec -- cargo build --locked --profile
bootstrap -p struo-cli` and keep separate binary paths. The measured candidate
is the recorded baseline plus `results/candidate.patch.gz`. Save the
[original harness](https://github.com/tuist/struo/blob/376ec24ab7fc16f3c53aa312846e3bb628f7e23d/benchmarks/direct-c/paired.py)
as `/tmp/direct-c-historical.py` and run:

```sh
git clone https://github.com/madler/zlib /tmp/struo-zlib
git -C /tmp/struo-zlib checkout 51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf
python3 /tmp/direct-c-historical.py \
  --upstream /tmp/struo-zlib --before /path/to/baseline --before-rev BASE_SHA \
  --after /path/to/candidate --after-rev CANDIDATE_SHA \
  --ninja /path/to/ninja --tracker --pairs 20 --profile --out /tmp/struo-c-results
```

See [binary and tool provenance](results/meta.json), [all timed samples](results/samples.json),
and the [summary](results/summary.json). `results/raw.tar.gz` contains all timed
stdout, stderr, wall times and Struo session logs, plus seeds, standalone
process traces and the earlier trial results (which used superseded
policies). `results/verification.tar.gz` contains the regression evidence.

## Pre-shared-baseline control

Both Struo lanes use the same `a4e3a1a34c2bae30c4cf158b851024271012be64`
binary and enable `deterministic_archive`. This historical control measures
run-to-run variation without mixing in the first round's archive-policy
difference. The current harness no longer creates its full-tree fixture.

All 180 timed builds passed, including executable checks, archive hash
comparisons, and expected action counts. Median / exploratory nearest-rank
p95 in milliseconds, 20 samples per cell:

| Scenario | Struo A | Struo B | Ninja |
| --- | ---: | ---: | ---: |
| No change | 5.65 / 7.68 | 5.39 / 7.59 | 0.98 / 1.20 |
| C++ comment edit | 260.09 / 290.60 | 256.56 / 292.50 | 214.73 / 263.36 |
| C semantic edit | 230.57 / 266.60 | 236.51 / 269.07 | 28.64 / 34.67 |

Both Struo lanes skipped the archiver on every comment edit and trailed
Ninja in median and p95 in all three scenarios. Separate `execve` traces
show no toolchain processes on the no-op, but both `cc --version` and
`c++ --version` on each warm-edit path, before the one actual compilation.
The traces identify extra work, not how much wall time removing it would
save.

[Provenance](results/pre-shared-control/meta.json),
[samples](results/pre-shared-control/samples.json),
[summary](results/pre-shared-control/summary.json), and
[raw logs and traces](results/pre-shared-control/raw.tar.gz).

## Shared-baseline release control

This historical control still used the full zlib checkout. Both Struo lanes
used the same optimized release binary from
`3944091b345d977f61d31f628f0a245d58c8977b`, built with
`mise exec -- cargo build --locked --release -j 5 -p struo-cli`. This is
historical evidence only, not an invocation of the current isolated harness.
The pinned [zlib checkout](https://github.com/madler/zlib/tree/51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf),
edit sequence, compiler flags, artifact check, and Ninja 1.13.2 binary are
unchanged. The orb exposed an x86-64 AMD EPYC host with 16 logical CPUs and
7.8 GiB visible memory. There was no explicit memory-limit override.

All 180 timed builds passed the existing executable, archive hash, and
action-count checks. Median / exploratory nearest-rank p95 in milliseconds,
20 samples per cell:

| Scenario | Release Struo A | Release Struo B | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.46 / 3.68 | 3.43 / 3.64 | 0.81 / 0.85 |
| C++ comment edit | 231.76 / 238.29 | 231.16 / 234.81 | 210.09 / 213.10 |
| C semantic edit | 198.41 / 203.22 | 199.21 / 201.48 | 26.51 / 26.83 |

All Struo medians and p95s trail Ninja. This is not a paired comparison
against the older bootstrap run: the revision changed as well as the build
profile. In the first Struo A semantic-edit sample, 161 ms elapsed from
the receipt-validation log entry to the first action-cache entry, whereas
the compile and archive action execution logged 18 ms and 10 ms. That
interval includes multiple phases. A follow-up process trace showed four
CMake invocations before the two compiler version probes and compilation.
This is not an isolated direct C comparison.

[Provenance](results/2026-11-29-3944091b-release-control/meta.json),
[samples](results/2026-11-29-3944091b-release-control/samples.json),
[summary](results/2026-11-29-3944091b-release-control/summary.json), and
[raw logs and traces](results/2026-11-29-3944091b-release-control/raw.tar.gz).

## Isolated direct C release control

Build `e84417df1e048c61c70fbbe1fa73551ab85c71fe` with the same release
command above. With the pinned zlib checkout and Ninja 1.13.2 available, run:

```sh
python3 benchmarks/direct-c/paired.py \
  --upstream /tmp/struo-zlib --ninja /path/to/ninja-1.13.2 \
  --before /path/to/struo-e84417df --before-rev e84417df1e048c61c70fbbe1fa73551ab85c71fe \
  --after /path/to/struo-e84417df --after-rev e84417df1e048c61c70fbbe1fa73551ab85c71fe \
  --before-deterministic-archive --tracker --pairs 20 --profile --out /tmp/struo-c-isolated
```

The current harness (`fixture = "zlib-direct-sources-v1"`)
copies only the pinned source and header inputs, not the unrelated native
project manifests. Neither route changes compiler flags or archive members.
All 180 timed builds passed their executable, checksum, and action-count
checks. Nine separate process traces recorded no CMake invocations. The
trace guard failed on the old full-tree fixture and passed after isolation.

All isolated tables below compare end-to-end builds under different cache
policies, not overhead for matched actions. Ninja reruns the archive after
the C++ comment edit; both Struo lanes reuse it by object contents. Ninja's
archive rule also invokes a shell and `rm`, while Struo runs its archive tool
directly and performs declared cleanup itself. Published follow-up evidence
preserves samples and log events with orb-local path prefixes replaced.
File-probe diagnostics retain only relevant excerpts.

Median / exploratory nearest-rank p95 in milliseconds, 20 samples per cell:

| Scenario | Release Struo A | Release Struo B | Ninja |
| --- | ---: | ---: | ---: |
| No change | 4.10 / 6.55 | 4.28 / 5.57 | 1.01 / 1.40 |
| C++ comment edit | 238.85 / 256.62 | 247.39 / 261.22 | 229.63 / 245.10 |
| C semantic edit | 58.06 / 66.34 | 57.82 / 62.80 | 30.45 / 36.50 |

The semantic edit still has the largest absolute median gap. In the first
Struo A sample, about 18 ms elapsed between receipt validation and the first
action-cache event, then compile and archive execution logged 22 ms and
12 ms. A separate traced edit put the compiler version subprocesses about
1.3 ms apart, not enough evidence to explain the remaining gap. The old
161 ms interval is not a direct C bottleneck, and fixture isolation is not
a Struo runtime speedup. Timing covers warm source edits, not header edit,
compiler replacement, or semantic revert lanes.

[Provenance](results/2026-11-29-e84417df-isolated-release/meta.json),
[samples](results/2026-11-29-e84417df-isolated-release/samples.json),
[summary](results/2026-11-29-e84417df-isolated-release/summary.json),
[raw logs](results/2026-11-29-e84417df-isolated-release/raw.tar.gz), and
[diagnostic traces](results/2026-11-29-e84417df-isolated-release/diagnostics.tar.gz).

## Release comparison after shared prelude reuse

The isolated fixture, archive policy, and toolchain are unchanged. Build
`e84417df1e048c61c70fbbe1fa73551ab85c71fe` and
`5452b869e25d2c044d6decf466908031d3797c8e` with
`mise exec -- cargo build --locked --release -j 5 -p struo-cli` and pass their
separate binaries as `--before` and `--after`, respectively. The latter
includes immutable built-in prelude reuse. This compares two main revisions,
not an isolated cherry-pick of the prelude change.

All 180 timed builds passed. Median / exploratory nearest-rank p95 in
milliseconds, 20 samples per cell:

| Scenario | Prior release | Latest release | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.47 / 4.87 | 3.53 / 5.74 | 0.84 / 1.22 |
| C++ comment edit | 223.70 / 264.52 | 224.61 / 269.89 | 208.32 / 253.98 |
| C semantic edit | 50.43 / 60.78 | 50.22 / 70.71 | 26.08 / 31.01 |

The paired run shows no clear improvement for direct C. The semantic-edit
median moved by 0.21 ms, its p95 rose, and the latest median still trails
Ninja by 24.14 ms. In the first semantic-edit pair, the interval from
receipt validation to the first action-cache log was about 17 ms on the
prior binary and 18 ms on the latest. These samples do not isolate the
cost within that interval or establish a tail-latency regression.

[Provenance](results/2026-11-29-5452b869-prelude-release/meta.json),
[samples](results/2026-11-29-5452b869-prelude-release/samples.json),
[summary](results/2026-11-29-5452b869-prelude-release/summary.json), and
[raw logs and traces](results/2026-11-29-5452b869-prelude-release/raw.tar.gz).

## Release comparison after the combined resolver landed

Repeat the isolated release comparison with `5452b869e25d2c044d6decf466908031d3797c8e`
and `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d`, using the same build command,
flags, archive policy, and upstream revision. All 180 timed builds passed.
Median / exploratory nearest-rank p95 in milliseconds, 20 samples per cell:

| Scenario | Prior release | Combined release | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.06 / 3.32 | 3.26 / 3.70 | 0.82 / 1.14 |
| C++ comment edit | 212.39 / 214.23 | 280.76 / 282.46 | 200.61 / 201.98 |
| C semantic edit | 49.35 / 49.94 | 118.26 / 119.71 | 26.78 / 27.40 |

Both warm-edit medians rose by about 69 ms. In the first semantic-edit pair,
receipt validation to the first action-cache event rose from 13 ms to 81 ms,
while the compile and archive execution logged 28 ms combined on both builds.
The separate traces show the same compiler probes and build tools with no
CMake. This comparison brackets many changes on main; it does not identify
which change added the pre-action time.

A separate file-syscall trace placed receipt validation to the cached
prelude-schema hit at 8.64 ms before and 58.19 ms after. A repeat with
allocator stacks located an evaluator allocation in built-in prelude
initialization. A same-size mapping lived for 44.8 ms in the earlier
trace; the match is a correlation across runs, not a stack attribution of
that duration. The combined release eagerly indexes exports by
parsing all built-in Starlark sources before reading the schema cache,
even with no project modules. This identifies work in the measured
interval, not its exact untraced cost or the cause of the whole regression.

[Provenance](results/2026-11-29-667fb3c5-resolver-release/meta.json),
[samples](results/2026-11-29-667fb3c5-resolver-release/samples.json),
[summary](results/2026-11-29-667fb3c5-resolver-release/summary.json), and
[raw logs and traces](results/2026-11-29-667fb3c5-resolver-release/raw.tar.gz).
See also the [pre-action diagnostic](results/2026-11-29-667fb3c5-resolver-release/pre-action-diagnostic.txt).

## Same-revision lazy export diagnostic

Build `3f34329df374151ebbdffdf74d2e2a888f7ccef4` twice in release mode,
applying the [retained delta](results/2026-11-29-3f34329d-lazy-exports/delta.patch.gz)
only to the second build. Both lanes use deterministic archives and the
isolated fixture. The candidate defers built-in export scanning until
workspace modules require it. This is the unpublished diagnostic patch, not
the later integrated implementation. All 180 timed builds passed.

| Scenario | Baseline | Lazy exports | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.35 / 3.59 | 3.41 / 3.87 | 0.82 / 1.18 |
| C++ comment edit | 283.54 / 285.18 | 241.21 / 243.91 | 201.90 / 203.24 |
| C semantic edit | 119.36 / 120.66 | 77.55 / 78.71 | 26.70 / 27.37 |

Values are median / exploratory nearest-rank p95 in milliseconds, with 20
samples per cell. Both warm-edit medians fell by about 42 ms, and the
candidate won all 20 pairs in each warm-edit lane but lost 15 of 20 no-op
pairs. All three Struo medians still trailed Ninja. The dependency owner
integrated the shared work separately.

[Provenance](results/2026-11-29-3f34329d-lazy-exports/meta.json),
[executed harness](results/2026-11-29-3f34329d-lazy-exports/paired.py),
[samples](results/2026-11-29-3f34329d-lazy-exports/samples.json),
[summary](results/2026-11-29-3f34329d-lazy-exports/summary.json),
[raw logs and traces](results/2026-11-29-3f34329d-lazy-exports/raw.tar.gz), and
[module tests](results/2026-11-29-3f34329d-lazy-exports/tests.log.gz).

## Rejected trial: reuse target-wide compile arguments

Two release binaries from `729b2da01f056ffa62e70bef4f17a757973b9acd`,
one with the trial patch, used the isolated fixture and the same archive
policy. The candidate assembled shared compile flags once per target while
keeping a separate argv and the same declared inputs per translation unit.
The independently owned lazy export patch was not included in either binary.

Median / exploratory nearest-rank p95 in milliseconds, 20 samples per cell:

| Scenario | Baseline | Shared flags | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.29 / 3.48 | 3.29 / 3.60 | 0.79 / 0.91 |
| C++ comment edit | 281.68 / 283.75 | 281.09 / 283.13 | 200.08 / 201.64 |
| C semantic edit | 118.63 / 120.50 | 118.32 / 119.66 | 26.31 / 26.88 |

All 180 builds passed the executable, hash, and action-count checks. Review
found no command expansion, ordering, or identity change. The warm-edit
medians moved by less than 0.6 ms, and no-op p95 was slightly worse. This
does not establish a meaningful speedup. The candidate was not shipped.

[Provenance](results/2026-11-29-729b2da0-shared-flags/meta.json),
[patch](results/2026-11-29-729b2da0-shared-flags/candidate.patch.gz),
[samples](results/2026-11-29-729b2da0-shared-flags/samples.json),
[summary](results/2026-11-29-729b2da0-shared-flags/summary.json), and
[raw traces](results/2026-11-29-729b2da0-shared-flags/raw.tar.gz).

## Release after lazy export indexing landed

Repeat the isolated release comparison with `729b2da01f056ffa62e70bef4f17a757973b9acd`
and `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d`, which includes the shipped
lazy export index. All 180 timed builds passed. Median / exploratory
nearest-rank p95 in milliseconds, 20 samples per cell:

| Scenario | Prior release | Latest measured release | Ninja |
| --- | ---: | ---: | ---: |
| No change | 4.15 / 5.61 | 4.52 / 4.82 | 1.02 / 1.30 |
| C++ comment edit | 312.50 / 326.31 | 270.29 / 278.50 | 227.21 / 236.27 |
| C semantic edit | 129.89 / 136.30 | 84.53 / 89.52 | 31.29 / 35.63 |

In the first semantic-edit pair, receipt validation to the first action-cache
event fell from 95 ms to 43 ms. Compile and archive execution logged 35 ms
and 36 ms combined, respectively. This compares main revisions and does not
attribute the entire improvement to the export index. The later release lost
13 of 20 no-op pairs (median paired change +0.29 ms), even though its no-op
p95 was lower. The remaining semantic
median gap is 53 ms. Changing archive flags cannot address the time before
the first action-cache event.

[Provenance](results/2026-11-29-e54b6bfe-release/meta.json),
[samples](results/2026-11-29-e54b6bfe-release/samples.json),
[summary](results/2026-11-29-e54b6bfe-release/summary.json), and
[raw traces](results/2026-11-29-e54b6bfe-release/raw.tar.gz).

## Release after prebuilt exports and selective resolver loading

Repeat the isolated release comparison with `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d`
and `1acf1903a3bf8775c3a5dcf4903a24586e94e6af`. The latter includes the
embedded export index and selective built-in resolver loading. All 180 timed
builds passed the executable, checksum and action-count checks, and nine
separate process traces showed no CMake launches.

| Scenario | Prior release | New release | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.70 / 4.10 | 3.68 / 4.06 | 0.88 / 1.09 |
| C++ comment edit | 249.56 / 256.92 | 248.74 / 253.12 | 208.14 / 210.38 |
| C semantic edit | 78.39 / 80.24 | 78.20 / 80.17 | 27.24 / 29.17 |

Values are median / exploratory nearest-rank p95 in milliseconds, with 20
samples per cell. The new release won 12 no-op pairs, 15 comment-edit pairs
and 10 semantic-edit pairs out of 20 in each lane. Median paired changes
were −0.06, −2.17 and −0.11 ms, respectively. Struo still trailed Ninja in
every lane. In the first semantic-edit pair, receipt validation to the first
action-cache event was 40.75 ms before and 40.60 ms after; compile and archive
execution logged 19 and 10 ms on both. The separate traces still show both
compiler version probes on warm edits. The comparison does not support a
material additional speedup or justify skipping those checks for wrappers.

[Provenance](results/2026-11-29-1acf1903-release/meta.json),
[samples](results/2026-11-29-1acf1903-release/samples.json),
[summary](results/2026-11-29-1acf1903-release/summary.json), and
[raw logs and traces](results/2026-11-29-1acf1903-release/raw.tar.gz).

## Linux host-command wait on warm edits

Three separate release runs with expanded logging (no syscall tracing)
reused the stored C analysis after a semantic edit. The table uses the
median elapsed time between adjacent log events, in milliseconds. These
intervals include all work between markers; their sum need not equal the
median totals of 40.77 ms before and 21.09 ms after.

| Interval | Baseline | Candidate |
| --- | ---: | ---: |
| Receipt validation to cached prelude schema hit | 11.59 | 12.07 |
| Schema hit to target build entry | 5.10 | 5.28 |
| Target entry to analysis task start | 0.10 | 0.11 |
| Analysis task start to stored analysis reuse | 21.84 | 1.95 |
| Analysis reuse to declared-action runner | 0.09 | 0.07 |
| Runner to first action preparation | 0.30 | 0.30 |
| First preparation to first action-cache result | 1.44 | 1.21 |

The memo path still reran `cc --version` and `c++ --version`. In a separate
syscall trace both probes had already exited when the parent's fixed 10 ms
sleep expired. The candidate changes the generic Linux blocking wait to use
process descriptor readiness without reaping; group cleanup and the existing
deadline checks still run. It does not change C toolchain identity, command
freshness, or input handling. Ninja's [dirtiness scan](https://github.com/ninja-build/ninja/blob/3441b633c2fe2c494e958780ba0f4227b1327634/src/graph.cc#L278-L354)
uses file metadata and recorded command hashes instead of running a compiler
identity probe. In [rules_cc's archive rule](https://github.com/bazelbuild/rules_cc/blob/9a290d2aa6c05f12c798918635f34f0f988abb8c/cc/private/rules_impl/cc_static_library.bzl#L54-L96),
the toolchain and object files are declared inputs. Neither comparison
justifies assuming that an arbitrary local compiler wrapper's version output
is stable when its executable is unchanged.

Using the isolated release command above, compare `1acf1903` with
`eaf0f422` plus the retained candidate patch. Only benchmarks changed
between those base revisions. The 20 paired rounds per scenario gave these
end-to-end medians / exploratory nearest-rank p95s in milliseconds:

| Scenario | Baseline | Candidate | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.99 / 4.25 | 4.05 / 4.75 | 0.94 / 1.30 |
| C++ comment edit | 262.84 / 271.64 | 242.76 / 253.74 | 221.15 / 228.77 |
| C semantic edit | 83.92 / 86.95 | 63.10 / 68.97 | 29.02 / 32.00 |

The candidate won 20 of 20 pairs in each warm-edit lane and 7 of 20 no-op
pairs. Median paired changes were +0.18, −18.64 and −19.55 ms, respectively.
All 180 timed builds passed action-count, checksum and executable checks.
Ninja remains faster in all three lanes, by 34.08 ms on the semantic-edit
median. The no-op does not enter the changed wait path.

The syscall check saw the original 10 ms sleeps on both compiler probes and
none on the candidate's normal path. Injecting `ENOSYS` from `pidfd_open`
restored the old wait without breaking the build. An injected positive
`ppoll` result while the child was still live switched to the bounded
fallback instead of polling the same descriptor again. These controls
were untimed. Fallback covers errno-returning syscall denials, not policies
that kill the process for making the call. Other platforms keep their
previous wait path.

[Provenance](results/2026-11-29-linux-host-command-wait/meta.json),
[samples](results/2026-11-29-linux-host-command-wait/samples.json),
[summary](results/2026-11-29-linux-host-command-wait/summary.json),
[candidate patch](results/2026-11-29-linux-host-command-wait/candidate.patch.gz),
[raw benchmark logs](results/2026-11-29-linux-host-command-wait/raw.tar.gz), and
[phase and fallback diagnostics](results/2026-11-29-linux-host-command-wait/diagnostics.tar.gz).

## Release baseline after the Linux wait change landed

The current release baseline, `d03b6cc53e5a4b1c0cf15f90bd2d5839017446fa`,
was paired with the earlier unpublished Linux wait candidate and Ninja 1.13.2.
This compares revisions, not a single patch. All 180 timed builds passed
the executable, checksum and action-count checks.

| Scenario | Earlier candidate | Current release | Ninja |
| --- | ---: | ---: | ---: |
| No change | 4.33 / 6.83 | 5.22 / 6.33 | 1.11 / 1.85 |
| C++ comment edit | 276.24 / 343.31 | 273.90 / 307.52 | 253.63 / 291.57 |
| C semantic edit | 72.31 / 92.62 | 70.59 / 88.04 | 34.51 / 42.17 |

Values are milliseconds, median / exploratory nearest-rank p95, with 20
samples per cell. The current release won 6 no-op, 11 comment-edit and 12
semantic-edit pairs out of 20 in each lane. Its semantic-edit median remains
36.08 ms behind Ninja.

In three separate expanded-log semantic edits, the median time from receipt
validation to the first action-cache result was 21.11 ms. Median intervals
were 11.64 ms to the schema-cache hit, 5.16 ms from that hit to target build
entry, 0.11 ms to analysis start, 2.42 ms to reuse the stored analysis, and
1.71 ms from there to the first action-cache result. The derived-graph cache
logged reuse on all three C++ comment edits but none of the C semantic edits;
one separate semantic-edit file trace showed the cache record being written
but not opened for reading. The trace does not say why the reuse gate declined.
The pre-action time is not all cache decoding or Starlark evaluation.

[Provenance](results/2026-11-29-d03b6cc5-release/meta.json),
[samples](results/2026-11-29-d03b6cc5-release/samples.json),
[summary](results/2026-11-29-d03b6cc5-release/summary.json),
[raw benchmark logs](results/2026-11-29-d03b6cc5-release/raw.tar.gz), and
[phase logs](results/2026-11-29-d03b6cc5-release/phase-logs.tar.gz).

## Release baseline and rejected watcher fast path

The same 20-pair experiment compared `d03b6cc5` with release `a6e7b95c`
and the pinned Ninja 1.13.2. Both Struo revisions used deterministic archives.
All 180 timed builds passed the action-count, checksum and executable checks.
These are revision comparisons, not timings of a watcher patch.

| Scenario | `d03b6cc5` | `a6e7b95c` | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.61 / 3.88 | 3.68 / 3.99 | 0.87 / 1.12 |
| C++ comment edit | 225.46 / 229.95 | 225.72 / 229.18 | 205.31 / 209.53 |
| C semantic edit | 58.35 / 61.10 | 58.01 / 59.00 | 27.10 / 27.98 |

Values are milliseconds, median / exploratory nearest-rank p95, with 20
samples per cell. The later release won 9, 10 and 12 of 20 pairs against the
earlier one. Ninja was faster in all three lanes. Both Struo binaries were
built with `mise exec -- cargo build --locked --release -j 5 -p struo-cli`.

In three separate expanded-log C semantic builds on `a6e7b95c`, the median
receipt-validation-to-first-action-cache-result interval was 22.48 ms.
The median was 11.75 ms to the schema hit and 5.27 ms from the schema hit
to the target build entry. All three C++ comment edits reused the derived
graph, and none of the three C semantic edits did.

Separate socket tracing on `d03b6cc5` showed the semantic edit's first
barrier reported `source_changes: null` and `output_changes: []` from the
same tracker instance. It did not read the resolution record. The nested
C++ edit reported the changed source path and did read the record. Six
untimed same-inode, same-size rewrites with explicitly different mtimes
reproduced the asymmetry: three edits to the root file lost the source
window and three to the nested file named their path. The tracker's root
entry fingerprint includes mtime and length, so an ordinary root file
edit can force a watch rebuild and invalidate the source window.

The proposed Linux shortcut would retain the watcher and journal the root
pathname on an in-place edit. Review rejected it before implementation:
the changed pathname can have another input as a hardlink alias, and
endpoint identity and a fence do not establish continuous watch coverage
across replacement. Resolution reuse also needs to check coverage against
the record's own position, not just the digest cache's position. The safe
fallback is unchanged. The reviewed shortcut has no performance result.

[Provenance](results/2026-11-29-a6e7b95c-release/meta.json),
[samples](results/2026-11-29-a6e7b95c-release/samples.json),
[summary](results/2026-11-29-a6e7b95c-release/summary.json),
[raw benchmark logs](results/2026-11-29-a6e7b95c-release/raw.tar.gz), and
[untimed diagnostics](results/2026-11-29-a6e7b95c-release/diagnostics.tar.gz).

## Release baseline after faster schema-cache keys

Compared optimized releases `a6e7b95c` and `d9fadb99` with pinned Ninja
1.13.2. Both Struo lanes used deterministic archives. All 180 timed builds
passed the action-count, checksum and executable checks.

| Scenario | `a6e7b95c` | `d9fadb99` | Ninja |
| --- | ---: | ---: | ---: |
| No change | 4.30 / 5.36 | 4.39 / 5.22 | 1.00 / 1.22 |
| C++ comment edit | 251.30 / 262.86 | 248.09 / 262.88 | 226.02 / 239.33 |
| C semantic edit | 64.16 / 70.67 | 62.60 / 67.95 | 30.43 / 33.88 |

Values are milliseconds, median / exploratory nearest-rank p95, with 20
samples per cell. The later revision won 7, 11 and 12 of 20 pairs against
the earlier one. This comparison does not isolate a single change.

In three separate C semantic diagnostics on `d9fadb99`, the median was
11.19 ms from receipt validation to the cached schema hit and 23.70 ms
from receipt validation to the first action-cache result. Separate debugger
entry/return probes put built-in source initialization at 10.10–16.14 ms,
including 2.38–3.57 ms for the nested index evaluation. Breakpoints perturb
these timings; the diagnostic locates work, it does not estimate speedup.

[Provenance](results/2026-11-29-d9fadb99-release/meta.json),
[samples](results/2026-11-29-d9fadb99-release/samples.json),
[summary](results/2026-11-29-d9fadb99-release/summary.json),
[raw benchmark logs](results/2026-11-29-d9fadb99-release/raw.tar.gz), and
[untimed diagnostics](results/2026-11-29-d9fadb99-release/diagnostics.tar.gz).

## Top-level embedded prelude lookup

The candidate checks exact top-level filenames before falling back to a
recursive lookup. All indexed sources currently live at the top level. This
avoids repeatedly walking embedded example trees without changing source
order, validation, or the bytes read. Neither toolchain logic nor watcher
semantics changed.

| Scenario | `d9fadb99` | Candidate | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.55 / 3.75 | 3.64 / 3.78 | 0.85 / 1.03 |
| C++ comment edit | 224.39 / 227.25 | 220.07 / 222.40 | 204.95 / 207.79 |
| C semantic edit | 55.79 / 56.99 | 51.20 / 52.38 | 26.51 / 29.10 |

Values are milliseconds, median / exploratory nearest-rank p95, with 20
samples per cell. The candidate won 20 of 20 pairs in both edit lanes and
7 of 20 no-op pairs. Median paired changes were +0.05, −4.65, and −4.90 ms
respectively. All 180 timed builds passed the action-count, checksum, and
executable checks. Ninja remained faster in all three lanes.

[Provenance](results/2026-11-29-root-prelude-lookup/meta.json),
[samples](results/2026-11-29-root-prelude-lookup/samples.json),
[summary](results/2026-11-29-root-prelude-lookup/summary.json),
[candidate patch](results/2026-11-29-root-prelude-lookup/candidate.patch.gz), and
[raw benchmark logs](results/2026-11-29-root-prelude-lookup/raw.tar.gz).

## Post-lookup release baselines

Both runs used 20 pairs per scenario against pinned Ninja 1.13.2. Values
are milliseconds, median / exploratory nearest-rank p95. All 360 timed
builds passed action-count, artifact checksum, and linked executable checks.

| Scenario | `d57cb8ca` | Ninja, same run | `e94dabd3` | Ninja, same run |
| --- | ---: | ---: | ---: | ---: |
| No change | 2.90 / 3.40 | 0.78 / 1.20 | 3.61 / 4.45 | 0.88 / 1.06 |
| C++ comment edit | 209.53 / 211.89 | 196.98 / 204.57 | 220.37 / 224.36 | 205.31 / 213.44 |
| C semantic edit | 46.07 / 47.84 | 24.61 / 25.71 | 50.70 / 52.58 | 26.38 / 27.08 |

Compare tools within each run. The second run also includes a fresh
`d57cb8ca` control, whose medians were 3.37, 218.60, and 49.61 ms. The
revision comparison does not isolate any individual patch.

Three untimed expanded traces on `d57cb8ca` put median semantic-edit
receipt validation to schema hit at 4.97 ms, schema hit to target entry at
4.77 ms, and receipt validation to the first action-cache result at 13.69 ms.
Separate debugger probes put built-in source initialization at 2.99–3.16 ms,
including 1.78–1.89 ms for index evaluation. Schema-cache loading took
1.57–1.71 ms in the two cache-hit debugger runs; the first run used a
different executable and populated its schema cache. These debugger timings
are diagnostic and are not speedup estimates. No generated-index candidate
was built: the measured interval does not by itself justify a new format.

[`d57cb8ca` samples](results/2026-11-29-d57cb8ca-release/samples.json),
[provenance](results/2026-11-29-d57cb8ca-release/meta.json),
[summary](results/2026-11-29-d57cb8ca-release/summary.json), and
[raw logs and diagnostics](results/2026-11-29-d57cb8ca-release/raw.tar.gz).

[`e94dabd3` samples](results/2026-11-29-e94dabd3-release/samples.json),
[provenance](results/2026-11-29-e94dabd3-release/meta.json),
[summary](results/2026-11-29-e94dabd3-release/summary.json), and
[raw logs](results/2026-11-29-e94dabd3-release/raw.tar.gz).
