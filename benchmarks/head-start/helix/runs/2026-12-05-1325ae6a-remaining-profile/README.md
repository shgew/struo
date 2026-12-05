# Memo reuse first, incremental application next

Three alternating pairs reproduce the fresh-consumer benefit of restoring only
the analysis memo. Two CPU profiles identify repeated expansion application as
the largest remaining sampled user-CPU cost after memo reuse. Resource-pool
admission is a smaller measured cost and is not the next recommended change.
This diagnostic changes no product code.

## Exact candidate and workload

The executable is the previous normal optimized release candidate, SHA-256
`8fea0784238fdbd1b5422400fcb73257810150533b3c69e2905474c8811613db`.
Its source is [main 1325ae6a](https://github.com/tuist/struo/commit/1325ae6a71c19b4bcce8b2b53996ff16f2c4c2bd) plus patch
`0ca6a4d66735edb8028decda7d7a7b04a70d64c4454eb80f346c7801a83a9239`.
Both hashes were rechecked after profiling. This excludes newer main changes.
No instrumented build, source optimization, commit, push or merge occurred.

The fixture, dependency preparation, Rust/Cargo 1.100.1, dev/debug=0,
disabled grammars, native incremental defaults and fixed checkout path match
the preceding `2026-12-04-1325ae6a-fresh-replay-final` experiment. The Helix
upstream is `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`; the prepared base is
`d19f4436ed7feaf1604cbf657269df3ec444ff1f`.
`profile.py` imports the retained prior driver. It uses the same environment
and default resource budgets, a local CAS provider, and no network cache.
Each consumer starts from a new clone at the same path and an independent copy
of one newly primed cache snapshot. OS caches remain unflushed. No competing
build, rendering or browser workload runs during measurement.

The memo variant additionally copies only `.struo/analysis`, not graph replay,
outputs, receipts or compiler state. This is a same-path restoration control,
not an implemented checkout-independent memo. It does not prove relocation
compatibility. Acquisition before seeding is prefetched and unmeasured; this
run's empty-cache seed build costs 27.928 s, n=1, outside consumer timings.

## Six ordinary runs reproduce the memo benefit

Seconds, n=3 per variant. Profiled, syscall-traced and resource-accounting
diagnostics are excluded from these medians.

| Variant | Build median | Build range | Restore plus build median |
| --- | ---: | ---: | ---: |
| Fresh consumer, no memo | 8.653 | 8.607–8.695 | 8.812 |
| Fresh consumer plus analysis memo | 5.821 | 5.473–5.855 | 6.088 |

The median difference is 2.832 s build-only or 2.724 s including restoration.
These are differences of medians, not a predicted production speedup.
Each consumer hits 845/845 cached actions. The first variant evaluates 21
expansions; the second reuses all 21 with zero new evaluations. Both materialize
548 directory snapshots. This run does not remeasure mbx, warm-local edits,
leaf/core changes, cloud caching, cold native builds or peak memory.

## CPU stacks identify repeated application work

The two accepted memo captures have 797 and 867 user-CPU samples, respectively,
at 199 Hz using 16-KiB DWARF call stacks. Their sampled CPU totals are 4.005
and 4.357 s. This is aggregate sampled user CPU, not elapsed time or a complete
critical-path breakdown. Inclusive parent/child groups overlap and must not
be added together. Optimized inlining and truncated/unresolved stacks limit
attribution; zero samples are not evidence of zero cost.

`DeferredState::apply_expansion` accounts for 2.035 and 2.166 sampled CPU seconds,
50.82% and 49.71%. Its nested whole-graph validation accounts for 0.618/0.643 s
(15.43%/14.76%); `BuildState::new` accounts for 0.598/0.653 s
(14.93%/14.99%); reachability reconstruction accounts for 0.236/0.256 s.
Decompression accounts for 0.286/0.322 s and dependency-input assembly for
0.271/0.266 s. Deferred evaluation drops to 0.296/0.256 s with the memo.

The fresh, non-memo CPU capture attributes 3.583 of 7.367 sampled user-CPU
seconds (48.64%) to deferred evaluation and 1.869 s (25.38%) to application.
This supports retaining memo reuse as the first fresh-consumer optimization.

Source inspection confirms that application clones the target map and graph,
extends reachability, validates the graph, replaces `BuildState`, and rebuilds
`PartialReadiness` after each expansion. The next application change would
belong in `analysis/scheduler/deferred.rs::apply_expansion` and
`analysis/scheduler/state.rs`, with validation support in the frontend
workspace validator. It should preserve unchanged readiness/dependency state
and avoid repeated validation of unchanged graph portions while preserving
cycle, visibility, promise/conflict and started-target checks. This report
does not claim all sampled time can be removed or propose skipping validation.

## Reservation counts do not justify changing admission first

Each memo profile queues 9,355 16-MiB requests. The frequent small request is
1,250 bytes in this fixture, not the other orb's 1,052 bytes. Counts represent
resource reservations, not actual allocations or resident memory.

Caller-attributed pool/queue functions account for only 0.060/0.070 sampled
user-CPU seconds (1.51%/1.61%). The logs sum acquired-request waits to
16/38 ms, maximum 4/5 ms, at millisecond resolution. Sub-millisecond waits and
inlined work prevent treating these as an exact total admission cost. Generic
type names containing `ResourcePermit` are not classified as pool execution:
CAS decompression callbacks hold such permits without running pool code.

## Filesystem probes remain significant

A separate untraced resource-accounting control completes in 5.506 s with
5.538 user and 3.621 system CPU seconds, including child processes. CPU totals
can exceed elapsed time because threads run concurrently. This is one control,
not a full elapsed-time decomposition.

A targeted syscall trace follows Struo threads but detaches exec'd children,
including the detached change tracker. It counts 2,751,814 `readlink` calls
(2,751,717 failures) and 642,698 `statx` calls (46,437 failures).
Failed `readlink` probes are consistent with checking non-symlink path
components, not evidence of missing build outputs. Its 32.962 s elapsed and
41.182 s summed syscall durations include tracing overhead and concurrent
threads; neither belongs in the benchmark table.

Thirteen stacks in the first accepted memo capture contain canonicalization:
eight place it under validation's glob collection and five under materialization
path footprints. This establishes both callers, but does not divide millions
of syscall events or kernel time between them. Incremental graph validation
therefore has supporting filesystem evidence as well as user-CPU evidence;
materialization footprint calculation remains another investigation target.

## Retained failures and capture corrections

The initial default `perf record` succeeds, then hard-links the executable
into its build-ID cache. Its ctime changes, invalidating Struo's memo identity.
The following requested memo profile builds successfully but evaluates all 21
expansions; its driver assertion fails. Both builds/logs remain as excluded
diagnostics. `--no-buildid-cache` fixes the capture setup. After regenerating
the memo, both accepted memo profiles reuse 21 expansions and binary stat
checks before/after the corrected pair match. Accepted reports show zero lost
samples. The executable content hash never changes.

An attempted GNU-time wrapper fails before launching the build because
`/usr/bin/time` is absent. Its empty output directory and exception remain;
Python child-process resource accounting replaces it.

The first full `strace -f` capture completes its build, then waits for the
detached tracker. After confirming its PID, the diagnostic terminates that
disposable child. All action/output checks pass, but the wrapper's 153.230 s
duration includes the post-build wait. It remains excluded from timing and
syscall attribution. The targeted trace uses detach-on-exec and finishes
without that intervention.

The first offline verification rejects nondeterministic ordering of tied
inclusive symbols. The analyzer now sorts equal-weight symbols by name;
CPU weights, counters and timing observations do not change.

## Evidence and reproduction

`analysis.json` contains derived timings, sample counts, inclusive symbols,
counter totals and both memo captures. `raw/*/sample.json`, compressed session
logs and symbolic perf stacks retain observations. `profile.py` and
`analyze.py` retain execution/analysis logic. `inputs/` copies the preceding
run's imported `run.py`, source patch, fixture bundle and compiler/build pins
without changing their contents. The retained driver now imports that local
copy so the review archive carries its dependencies.

To reproduce, provide the pinned executable and prepared dependency store at
the driver's documented paths, select an unused results directory, run
`profile.py`, then `profile.py retry-profiles`, `profile.py confirm`,
`profile.py system` and `profile.py syscalls`. Demangle each accepted perf script
with `c++filt -s rust` before running `analyze.py`. Corrected runs disable perf
build-ID cache updates. The diagnostic removes disposable checkout/cache paths;
do not point it at a human checkout. `verify.py` checks retained data offline.

Raw perf files contain process-stack memory. They stay in a local private
archive and are excluded from the review archive. Symbolic stacks/reports,
checksums and logs suffice to regenerate this report. Temporary cache seeds,
memo snapshots and checkout/output directories are removed after validation.
The existing uncommitted candidate and historical evidence remain intact.
