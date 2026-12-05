# Graph loading repeats large cached payloads

The next optimization candidate is the cached graph representation and its
key construction, rather than removing validation. No product code changes,
speedup, native parity or memory reduction are established by this diagnostic.

## Question and scope

Profile graph loading and validation on the exact unpublished complete-input
release executable. Six separately instrumented warm leaf edits provide 2,675
Struo-process user-CPU samples. Keep these apart from the existing 20-pair
unprofiled candidate benchmark. A seventh profile misses graph reuse and is
retained separately, including the assertion that interrupted its pair.

## Pinned inputs and reproduction

- Struo base: `87c02a0c5ad04f8149206ea615d43a37ea9a4826` plus `source.patch`.
  This is not an exact current-main release. Binary:
  `/home/user/helix-benchmark-state/struo-complete-inputs`, SHA-256
  `f63ee8f021e3e7557bbca6b2316215e6867ffbc18e60c0b074c8e2941d73258d`.
- Helix: `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0,
  automatic grammar acquisition disabled. Rust/Cargo 1.100.1; full source,
  host, toolchain, setup and command provenance in `meta.json` and its embedded
  `warm_metadata`.
- Independent native/Struo compiler and output state, native incremental
  defaults, prefetched dependencies, unflushed OS cache, local cache only.
  Struo local execution state remains enabled with a 2-GiB maximum, eight
  CPU slots, affinity 0–7 and a 6-GiB scheduling memory budget. Active states
  retain the previous benchmark's storage layout. No competing builds,
  profiling or rendering run during capture.
- Inherited `cpu-clock:u`, 499 Hz, 16,384-byte DWARF stacks, perf 6.8.12.
  Cargo diagnostic builds also use `--timings`. The wrapper removes perf's
  added environment variables and restores PATH; a complete direct/profiler
  environment equality check passes without exporting environment values.
- Reproduction requires the retained warm state. Run `mise exec -- python3
  profile.py`, then the retained `resume-profile.py` only for the recorded
  interrupted state, and `mise exec -- bash export.sh`. Both measurement
  scripts refuse overwriting sample records. The historical main functions in
  imported helper files are not entrypoints for this experiment.
- Recheck exported evidence without the binary or fixture with
  `mise exec -- python3 analyze.py`. `inventory.py` describes the post-revert
  graph cache; rerunning it later describes the then-current cache instead.

## Results

Original, unprofiled warm leaf trace boundaries, n=20 each:

| Boundary or interval | Median | Range |
| --- | --- | --- |
| Session start through derived-graph reuse | 186.077 ms | 165.886–209.458 ms |
| Derived reuse through settled-graph reuse | 221.421 ms | 207.887–250.867 ms |
| Session start through settled-graph reuse | 411.041 ms | 374.673–447.904 ms |
| Session start through first command | 754.699 ms | 662.854–848.927 ms |
| Time outside the union of command intervals | 996.165 ms | 930.860–1151.600 ms |

These are independent medians of elapsed intervals, not pure graph-function
timers or a decomposition whose medians must sum. Existing end-to-end warm
leaf medians remain Cargo 1.820047 seconds and Struo 2.676817 seconds. This
diagnostic does not replace or improve that benchmark result.

Overlapping inclusive matches across 2,675 sampled Struo-process user-CPU
stacks, six profiles:

| Stack category | Samples | Share |
| --- | --- | --- |
| JSON operations across all callers | 664 | 24.82% |
| Dependency-input assembly | 396 | 14.80% |
| Settled snapshot reader, including nested work | 349 | 13.05% |
| Settled snapshot seed-key construction | 135 | 5.05% |
| Graph validation | 105 | 3.93% |
| Loading-input freshness checks | 42 | 1.57% |

Do not add these percentages or treat them as wall-time shares. Key
construction and validation are children of settled reading. JSON spans graph
decoding, hashing and other records. Inlining, incomplete call chains, unknown
symbols, user-only sampling and kernel/wait time limit attribution. Zero
matches for a named routine do not establish zero cost. Perf reports zero lost
samples. The default perf clock is not aligned to Python's monotonic clock on
this host; no timestamp-based CPU/trace phase attribution is used.

## The retained graph payloads contain repeated data

`graph-inventory.json` records the cache after restoring the source, not a
snapshot of every profiled round. Compact Python JSON re-encoding describes
payload sizes; it is not a Rust allocation or peak-memory measurement.

- `resolution.json` is 19,493,707 bytes for 109 targets. Forty-one targets
  contain the exact same deferred-expansion value. Those values occupy
  19,278,159 re-encoded bytes: 41 copies of one 470,199-byte value. The Rust
  target model uses `Arc<DeferredExpansion>`, but ordinary JSON serialization
  repeats the shared value and deserialization reconstructs it repeatedly.
- `deferred-graph.json` is 11,380,775 bytes for 826 settled targets.
  Definition-dependency lists occupy 10,103,978 re-encoded bytes across 758
  occurrences. There are 255 distinct lists, totaling 5,192,249 unique
  re-encoded payload bytes. Deduplication is an opportunity, not a measured
  implementation result or total-file-size prediction.
- The settled reader deserializes the full snapshot, rebuilds its seed key,
  checks loading/source/extraction/host evidence and validates the full graph
  before logging reuse. The key serializes the sorted seed graph into BLAKE3.
  That makes the repeated seed payload relevant to both decode and key work.
- Inside the 105 graph-validation sample stacks, glob expansion appears in
  40, visibility checking in 18 and cycle traversal in 17. These overlap.
  Source inspection confirms source-pattern checks still walk the filesystem.
  The evidence does not justify bypassing freshness or validation checks.

Source anchors: `analysis/deferred_replay/reader.rs::settled`,
`analysis/deferred_replay.rs::key`, `analysis/resolution_cache.rs::reuse_recorded`,
`struo-frontend/src/graph.rs::GraphTarget`,
`struo-frontend/src/workspace_validator.rs::validate_graph` and
`struo-frontend/src/loading.rs::LoadingInputs::validate_current`.

## Correctness and retained interruption

Twenty diagnostic builds succeed. Nine complete native/Struo pairs have
matching version/help output. Two observations are unpaired: the interrupted
second leaf Struo build and a later native control run after source restoration.
Do not pair those observations. Six qualified Struo leaf captures each show
one settled reuse, zero expansions, four commands and no changed observed
environment. All 20 original unprofiled logs also satisfy those conditions.
The six corresponding Cargo timelines each contain three helix-term units.
Sources are restored; executable and all pinned source hashes remain unchanged.

The interrupted second profile takes 9.830839 wrapper seconds and expands
21 rounds. Its build succeeds but fails the warm-state guard. Neither derived
nor settled reuse is reported, despite environment equality and no observed
environment changes. The logs do not establish why reuse missed. The original
excluded prime also does not report graph reuse. Preserve both, the initial
traceback and the exact continuation; do not present every build as a reuse
hit. The five additional leaf captures all reuse the settled graph. Profiled
durations include profiler overhead and do not form new performance statistics.
No acquisition or original seed-creation cost was remeasured. Prime/revert
observations remain in `samples.jsonl`.

No new semantic-change, dependency/option/removed-source, full-editor,
compiler-equivalence, product-test, RSS or memory-reduction result is claimed.
Previous product test counts are not new coverage. No new animation is made.

## Interpretation and next experiment

Preserving shared deferred payloads in the persisted seed graph and avoiding
their repeated key serialization is the first concrete optimization candidate.
Settled definition-list encoding is another measurable payload. Any change
must preserve canonical identity, ordering, input freshness, invalid-cache
fallback and explicit resource admission; corruption and changes must still
invalidate replay. Recheck the intermittent reuse miss separately. Validation
alone is a smaller sampled cost than the combined read/key path, and no
measured change yet closes the leaf loss.

## Evidence

`analysis.json`, `analysis-check.log`, `meta.json`, `graph-inventory.json`,
`validation.json`, `environment-check.json`, `resume-metadata.json`,
`profile.log`, `resume-profile.log`, exact scripts and source patch, raw
command/output/session records, 20 original leaf logs, seven Struo symbolic
profiles (including the miss), native symbolic profiles and Cargo timelines.
Raw perf files contain stack-memory captures and remain local, outside this
export. Wrapper child-resource deltas include perf and output checks, so are
not isolated compiler CPU or process-tree peak memory. Everything remains
local and uncommitted on `main`; no new push or merge occurred.
