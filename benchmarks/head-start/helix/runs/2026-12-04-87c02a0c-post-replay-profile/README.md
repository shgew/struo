# Remaining warm leaf-edit profile

Dependency-input assembly remains the largest identified application hotspot after the shared-label bookkeeping change. This investigation changes no product code and establishes no new speedup. The preceding unprofiled benchmark still loses all 20 leaf pairs: Cargo 1.537832 s versus Struo 2.115597 s, a 37.57% loss by ratio of medians.

## Question and scope

Profile the normal release used by the completed post-replay benchmark, not a new build. Distinguish steady graph-cache reuse from misses and diagnostic CPU samples from uninstrumented elapsed observations. Four alternating novel leaf pairs, plus unprofiled prime/revert pairs, complete 12 builds. Three Struo profiles reuse both graphs; round 2 misses them and remains separate.

## Pinned inputs and reproduction

Binary SHA-256: `341192bff312ed7d2a869f3c8a7ab38b07a1c36999245422a772415fcc4563ea`. Base revision: `87c02a0c5ad04f8149206ea615d43a37ea9a4826`, plus the retained source patch and 23 pinned product-source hashes. This is an unpublished local candidate, not exact latest published main. The build command and previously fetched origin/main are in `pins.json`; neither is a new build/fetch in this profiling task.

Helix revision: `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`. Native Cargo/Rust 1.100.1, hx/dev debug=0, disabled grammars, eight CPUs/slots, 6-GiB Struo scheduling budget, 2-GiB local execution state, independent warm native/Struo compiler/output state, native incremental defaults, prefetched dependencies and unflushed OS cache remain unchanged. Cache is local only. No competing compilation, rendering or profiling runs during capture. Initial dependency acquisition and original state creation are not repeated. The excluded prime/revert Cargo/Struo observations are 1.878935/4.057554 s and 1.686347/1.390862 s, n=1 each.

`profile.py` adapts the preceding compact-leaf collector and retains `original-driver.py` unchanged. Its inherited first-line docstring names the previous candidate; the executed binary override, pins and metadata identify this candidate. `warm-metadata.json` comes from the actual post-replay `candidate-rerun` population. The exact new comment patches and commands remain under `raw/`. Run collection through `mise exec -- python3 -B profile.py` only in a fresh run destination, with the original prepared states and pins.

Perf uses 499-Hz user-CPU sampling, inherited children, explicit CLOCK_MONOTONIC and 65528-byte DWARF captures. This increases stack depth from the previous 16-KiB profiles; it does not remove unknown/inlined frames or permit direct percentage-change attribution across these populations. Four pairs rather than six limit diagnostic storage. Raw captures occupy 687 MiB in a new tmpfs directory; the active CAS, compiler states and cache physical placement remain untouched. Reports use gzip. No peak-memory or diagnostic elapsed-time comparison is claimed.

The full child-environment control matches after restoring perf-modified PATH and removing its three injected variables. The 46-sample independent clock control passes. Maximum realtime/monotonic offset drift across the four Struo captures is 0.000000715256 s, below 1 ms; phase attribution excludes samples within ±1 ms of an event boundary. All eight profiler reports show zero lost samples.

## Results

Reanalysis uses the exact 20 unprofiled `candidate-rerun` leaf traces, not the new instrumented times. All 20 reuse both graphs, perform zero expansions and execute four commands. Median session time is 2.105080 s and command-union time 1.441015 s. Median time outside command intervals is 661.840 ms, including 199.753 ms of gaps/tail after the first command. Independent medians do not sum.

Before the first command, session-to-derived reuse is 90.911 ms, derived-to-settled 133.981 ms, session-to-settled 226.095 ms and settled-to-first-command 245.370 ms. Overall time before the first command is 466.671 ms. These elapsed intervals include other work and are not function CPU timers.

Steady diagnostic rounds 1/3/4 provide 1,000 Struo-process user-CPU samples. Inclusive buckets overlap:

| Identified work | Samples / 1,000 | Share |
| --- | --- | --- |
| Dependency-input assembly |157|15.7%|
| JSON across callers |126|12.6%|
| Settled graph reader, including nested validation |71|7.1%|
| Scheduler initialization |16|1.6%|

All 157 dependency-input and 16 scheduler-init samples occur after settled reuse and before the first command. That phase has 507 samples, including 77 JSON and 32 cached-target samples. There are 91 samples containing `read_dependency`, including 44 at the Fx path-map `get_mut` first frame; these occur before the first command. Assembly includes 83 of the 91 dependency-reader samples. Detailed first frames also show inserts, rehashing, allocation and conversion from the temporary hash map to an ordered tree. This supports reducing remaining repeated path merging and owned-map reconstruction rather than another scheduler-label change.

Source inspection confirms `spawn_ready` calls `dependency_inputs` before creating `build_one`, which constructs analysis/outcome keys and attempts outcome reuse. Ordinary dependencies and role edges merge their available paths; retained readers visit paths and clone new keys, while final readers transfer owned maps. Full definition-list hits still visit dependency edges for reader lifetimes/digests and reconstruct an owned BTreeMap from cached entries. The profile does not count full-list hits or resource-driven cache evictions, so it cannot assign a precise cost to either branch. Preserve ordered overrides, same-target handling, early-reader lifetimes, cache identity/freshness and resource reservations in any future optimization.

Settled validation appears in 33 samples, overlapping the 71 reader samples. Prelude compilation appears in 31 before derived reuse. Analysis-key construction appears in 33, including all 16 SHA256-first-frame samples; provider fingerprints overlap 15. Cached-target functions appear in 35 overall. Definition-input-cache entry teardown appears in 14 gaps/tail samples. These are secondary opportunities, not separate additive savings.

BLAKE3 appears in 180 samples: 73 after settled reuse before commands, 66 in gaps/tail, 34 during commands and 7 near boundaries. Only eight recover any Struo application caller, so the data cannot attribute all hashing to outcome keys or input assembly. There are 232 unknown first frames. Zstd appears in 96 samples, 94 during command intervals, with only one recovered application caller; this does not establish critical-path compression delay. The result identifies a substantial application hotspot, not the complete cause of the leaf loss.

## Retained miss and correctness

Round 2 misses derived and settled graph caches, expands 21 rounds and executes four commands. Its instrumented wrapper time is 9.545506 s; its Cargo counterpart is 1.890717 s. Both succeed and output checks match. No changed observed environment is reported, but the cache-rejection cause remains unverified. This miss and its profiles/logs remain in the export; only steady rounds 1/3/4 enter the pooled CPU attribution. The same population split must not silently remove slow runs from a new benchmark.

All 12 commands succeed, all six version/help output pairs match, and all four Cargo timelines contain the same three helix-term units: build-script run, library and hx binary. The collector restores the edited Helix sources. Independent final checks rehash the executable and all 23 product files and verify restored Helix sources. No new semantic-edit, full-editor, compiler-equivalence, product-test-suite or memory result is claimed. Prior test counts do not validate new code; this task adds no product code.

## Interpretation and limitations

The next supported optimization is avoiding repeated assembly of shared dependency paths before cached-target reuse, with targeted validation of precedence, readers and budgets. This is a recommendation, not an implemented fix or predicted speedup. The existing unprofiled loss remains 37.57%. CPU percentages describe overlapping sampled stacks, not shares of elapsed time; kernel time, waits and missing callers limit attribution. Instrumentation changes runtime and uses tmpfs memory, so its wall times cannot replace benchmark medians. This is neither cold-clean nor cloud-cache/restoration evidence.

## Evidence

Retain source pins/patch, exact collector/exporter/analyzer, raw command observations/logs/output checks, symbolic stacks and reports, Cargo timelines, environment/clock controls and final validation. Raw perf files contain stack-memory captures and remain local only, losslessly archived with per-file hashes in `raw-storage.json`; do not publish that private archive.

Offline verification after extracting the evidence archive: `sha256sum -c SHA256SUMS`, then `python3 -B analyze.py`. The analyzer reports `PASS 12 builds, six matching output pairs,20 unprofiled boundaries, four CPU profiles with verified clock alignment`, steady rounds 1/3/4 and miss 2. `analysis.json` retains phase/bucket details and first-frame/caller evidence. `collector.log` retains all instrumented observations. No animation, commit, push or merge occurs in this profiling task; earlier optimizations remain uncommitted and unpushed.
