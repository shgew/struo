# Shared scheduler labels reduce warm leaf bookkeeping

Post-replay time before the first command falls from baseline medians of 305.825/296.277 ms to 245.370 ms, a 19.77%/17.18% reduction. Leaf elapsed medians improve against both baseline brackets and their native controls, but Struo still loses all 20 Cargo pairs: 2.115597 s versus 1.537832 s. These local release executables and source changes are unpublished, uncommitted and unpushed.

## Question and source change

Reduce the measured post-replay scheduler/input bookkeeping without changing action identity, input precedence, reader lifetimes, validation or resource admission. Scheduler dependency edges now share each dependent label through `Arc<str>` instead of copying its string per edge. Preinitialized dependent lists also avoid constructing an owned lookup key per edge. In-memory scheduler/ranking maps and definition-input cache indexes use the existing fast hash implementation. Ordered ready-queue tie-breaking, persisted key encodings, input-map ownership and optional-cache reservations/eviction remain unchanged. Deferred scheduling owns its state, so borrowed labels would require self-referential state; shared ownership avoids that.

`incremental.patch` isolates this turn's three product files from the previous compact-graph candidate. Existing ranking tests adapt to the internal collection type; existing scheduler, input-precedence, repeated-role, partial-readiness and eviction cases remain the behavioral checks. No new public API or Starlark contract is introduced.

## Pinned inputs and method

- Struo base: `87c02a0c5ad04f8149206ea615d43a37ea9a4826`, plus each retained full patch. This is not exact fetched published main `84a103c1ff759da0286acd2c833385c28bd6c52f`.
- Previous executable SHA-256: `ba80f76b988e673dfd10bd4084e8bbe0c360746810787299896b109ef23f7b08`.
- Candidate executable SHA-256: `341192bff312ed7d2a869f3c8a7ab38b07a1c36999245422a772415fcc4563ea`.
- Build: `CARGO_TARGET_DIR=/dev/shm/struo-post-replay-target mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 2`. The normal release executable is copied and pinned before tests. Cargo's later test build produces a different executable (`124293425709ecc29c1cd8016fe1a31d26a4f106f11a2a4fac089dad57959626`); tests cover the same source snapshot, and the benchmark uses only the original pinned normal release executable. Direct fixture and semantic controls also exercise that pinned executable.
- Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0, grammars disabled, Rust/Cargo 1.100.1. Native incremental defaults remain enabled.
- Affinity 0–7, eight jobs/slots, 6-GiB Struo scheduling budget and 2-GiB local execution state. Independent native/Struo compiler and output states; local cache only, prefetched dependencies, unflushed OS cache. No competing build, render or profiler runs during capture. The temporary compilation/test target is removed first.

The previous executable supplies baseline blocks before and after the candidate, each with alternating Cargo/Struo pairs. Each main cell has 20 observations per tool: unchanged, cumulative novel leaf edits and cumulative novel core edits. Every complete block also retains one excluded prime, leaf/core revert pairs, five semantic-change/revert pairs and matching version/help checks. Sequential brackets and native controls expose some drift but do not remove it or establish a precise causal speedup.

Exact commands, host/toolchain details, setup patch, edits and cache conditions are in each block's `meta.json`. `pins.json` identifies both binary/source patches and 23 current workspace source hashes. The baseline blocks' checked workspace hashes describe the candidate worktree; their separate `baseline.patch` and executable checksum identify the older code actually timed.

## Results

Medians in seconds, n=20 per tool/cell:

| Scenario | Cargo before | Struo before | Cargo candidate | Struo candidate | Cargo after | Struo after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Unchanged | 0.080058 | 0.009371 | 0.087419 | 0.010413 | 0.090806 | 0.010760 |
| Novel leaf edits | 1.493894 | 2.259325 | 1.537832 | 2.115597 | 1.542095 | 2.214046 |
| Novel core edits | 2.376270 | 1.491131 | 2.512067 | 1.520485 | 2.190735 | 1.377764 |

The candidate wins 20/20 unchanged and core pairs, and loses 20/20 leaf pairs. Leaf ratio of medians is 1.375701, a 37.57% loss; median paired ratio is 1.390895. Core ratio of medians is 0.605272. Ratios of medians and medians of paired ratios are different statistics.

Raw leaf time improves 6.36%/4.45% against baseline-before/after. Native controls shift +2.94%/−0.28%, and Struo/Cargo ratios improve 9.04%/4.18%. Raw core time is 1.97%/10.36% worse than the baseline brackets, while Cargo is 5.71%/14.67% slower; core ratios improve 3.54%/3.76%. This does not establish an absolute core speedup. No-op ratios worsen 1.77%/0.53% while bypassing this patch, another indication of drift/noise.

Candidate exploratory nearest-rank build p95, n=20: unchanged Cargo 0.092079 s / Struo 0.011342 s; leaf Cargo 1.736036 s / Struo 2.854826 s; core Cargo 3.194177 s / Struo 1.772913 s. Baseline Struo leaf p95 is 2.955257/2.492721 s, so tail observations do not improve uniformly. These are exploratory build percentiles, not production tails or cache-request percentiles. Full ranges, both ratio methods and p95 values remain in every block's summary.

All 120 main edit observations across the three complete blocks reuse derived and settled graphs with zero expansions, executing four leaf or two core commands. All 60 no-ops reuse receipts with no commands. Derived/settled graph inventories retain identical canonical graph hashes, target counts and schemas.

Leaf elapsed intervals, n=20; independent medians do not sum and include other work:

| Interval | Baseline before | Candidate | Baseline after |
| --- | ---: | ---: | ---: |
| Through settled graph reuse | 228.235 ms | 226.095 ms | 220.501 ms |
| Settled reuse to first command | 305.825 ms | 245.370 ms | 296.277 ms |
| Before first command | 530.670 ms | 466.671 ms | 514.194 ms |
| Outside command intervals | 754.839 ms | 661.840 ms | 723.416 ms |

Outside-command time falls 12.32%/8.51%. These boundaries support the intended bookkeeping reduction; they are not isolated function timers, CPU attribution or peak-memory measurements.

## Primes, interruptions and storage

Excluded prime costs, n=1/tool, Cargo/Struo: baseline-before 3.825589/4.450103 s; interrupted candidate 4.818050/9.167317 s; fresh candidate rerun 2.561431/2.345902 s; baseline-after 2.374392/4.642129 s. Original dependency acquisition and initial state creation were not repeated. Graph/executable-switch and interrupted-state primes stay separate from warm results. This is not a cold-build, remote-cache or fresh-restoration comparison.

The first candidate stops at the disk safety threshold after 76 successful builds: prime, 20 unchanged pairs and 17 leaf pairs. Its samples, summaries, logs and outputs remain in `candidate/`; none enter the main comparison. `rerun.py candidate` repeats the whole candidate block into `candidate-rerun/`, using a new edit namespace to prevent reusing the interrupted novel edits. It retains its launcher hash alongside the original runner hash.

The after block stops at the same guard after 139 successful builds, after all main timing cells and part of semantic-change round 4. `after-interruption.jsonl` and its partial summary retain that prefix. `finish.py after` appends only the seven missing controls, including the missing Cargo half of the already-measured Struo pair. No main observation is repeated or replaced. The checker verifies the 139-row prefix byte-for-byte and validates all final pairs.

`storage-layout.json` records lossless compression of inactive raw profiles and restoration evidence, and cross-volume relocation of published media/evidence with hash-checked logical-path symlinks. The archives retain the originals and hashes. Active CAS, compiler state, outputs, logical paths and physical cache placement are unchanged. Storage work finishes outside timed commands; its changes and interruption epochs remain disclosed. Original raw stack-memory captures stay local, outside the downloadable evidence.

## Correctness and limitations

Fresh release graph-analysis tests: 292 passed, zero failed, seven ignored. Deferred replay integration: 56 passed, one failed, `scheduled_handoff_rejects_insufficient_usable_memory_without_hanging`. The same fixture succeeds with both pinned normal release executables and emits `ranran`; its expected rejection already fails in the previous candidate. Strict release CLI Clippy, formatting and diff checks pass. The initial unsupported `--lib` test command remains in its log; CLI tests run through `--bin struo`.

The offline checker verifies 438 complete-population builds plus 76 interrupted builds, 257 matching version/help pairs, 15 semantic changes and 15 reverts, retained session logs, graph identities and summaries. Live checks rehash both executables and all 23 source files and confirm restored Helix sources. Successful version/help and semantic-prefix probes are not complete compiler equivalence or full-editor behavior proofs. No new dependency, compiler-option or removed-source control, full-workspace suite, ShellSpec, all-target Clippy, macOS result or peak-memory claim is made. No root Tuist configuration exists. The leaf loss remains.

## Evidence and regeneration

Retain all scripts, source patches, pins, metadata, samples, stdout/stderr, version/help outputs, source edits, compressed session logs, graph inventories, summaries, interruption prefixes, continuation controls, test/lint logs and storage provenance together. Regenerate with `python3 verify.py`; add `--live` only in the original workspace with its pinned executables/fixture. `compare.py` recomputes bracket ratios and elapsed boundaries; `check.py PHASE` independently checks each complete population. The archive excludes Python bytecode caches and all raw perf stack-memory captures.

No animation, commit, push or merge belongs to this turn. The requested local optimization and warm-local comparison are complete; publication remains separate.
