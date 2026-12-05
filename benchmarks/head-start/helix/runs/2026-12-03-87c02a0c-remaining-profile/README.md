# Helix remaining overhead

Graph processing remains the largest measured Struo CPU cost after fixing repeated directory restoration. Leaf and core builds spend most of their session before the first declared command. Prioritize reducing graph-wide work when applying expansions, then reduce expansion/evaluation work; investigate cache-stream encoding separately. These are optimization targets, not measured speedup promises.

## Question and scope

This diagnostic profiles the exact unpublished directory-reuse executable from the preceding experiment. It does not change production code or replace that experiment's five-round comparison. The same prepared Helix fixture, source edits and immutable same-orb filesystem-store seed are reused. Fresh local outputs/compiler state are absent; dependencies are prefetched, native incremental defaults are enabled and OS cache is unflushed. No cloud/network cache claim is made. The original 58.908-second seed cost, source building, setup, resetting and output checks are excluded.

## Pinned inputs and reproduction

- Struo source base `87c02a0c5ad04f8149206ea615d43a37ea9a4826` plus retained `source.patch`, including metadata batching and directory reuse. Binary SHA-256 `7382fad09226547cb169528e0db01fdfde8f65a5e0bac317c984fba0889b0fe3`, checked before and after. The executable is the same local release build as the preceding experiment, not an exact-current-main or published-release build. Source hashes still match the preceding metadata.
- Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, Rust/Cargo 1.100.1, hx/dev debug=0, grammar builds disabled. Affinity 0–7, eight jobs/slots, 6-GiB Struo scheduling budget. Full inherited host/compiler/workload provenance is in `meta.json`; current resource limits and source checks are in `environment-check.json`.
- No competing build, render or browser ran alongside measurement. Five sequential observations: profiled unchanged, profiled leaf, native leaf with Cargo timings, profiled core, native core with Cargo timings. Each starts from independently reset state at the original fixed working path.
- `profile.py` uses the preceding retained `original-driver.py` without changing its environment or build argv, except adding the profiler around Struo and `--timings` to Cargo. The driver copy, exact argv and raw outputs are retained here. To reproduce, recreate the original prepared fixture and pinned binary first; run `mise exec -- python3` on this run's `profile.py` in a new destination. It refuses existing samples.
- `/usr/lib/linux-tools-6.8.0-151/perf record -e cpu-clock:u -F 99 --call-graph dwarf,8192` samples user CPU, including inherited children. Reports show zero lost samples. Raw stack-memory captures remain local; exported symbolic stacks are demangled using `c++filt -s rust`. Incomplete/unknown call chains and inlining limit attribution. CPU percentages below are inclusive sample counts, not wall-time shares; categories can overlap.

## Most delay precedes compilation

Separate profiled sessions, n=1 each, seconds from Struo session-start/session-finish log events:

| Scenario | Session wall time | Before first declared command | Union of command intervals | Other time after first command |
| --- | --- | --- | --- | --- |
| Unchanged | 17.884 | No declared commands | 0 | Entire session is non-command work |
| Leaf | 22.702 | 16.477 | 5.569 | 0.657 |
| Core | 25.430 | 16.001 | 8.653 | 0.776 |

Intervals include build scripts, rustc and linking, and their union avoids counting concurrent processes twice. The last column is the remainder after subtracting pre-command time and command union. Commands may overlap orchestration work, so command intervals are not exclusive CPU attribution. No-command refers to declared graph actions; host probes can still launch processes.

The full wrapper observations, including perf startup/drain, are 18.432 s unchanged, 23.532 s leaf and 26.187 s core. Separate native controls with Cargo timing instrumentation take 20.700 s leaf and 21.612 s core. These single observations are not new benchmark statistics and must not replace or be pooled with the preceding n=5 medians.

The same delay exists without profiling. Reanalysis of all five preceding candidate logs gives session-to-first-command medians of **20.782 s leaf** (17.202–22.343) and **21.686 s core** (15.779–22.614). The exact copied logs, checksums and values are retained under `unprofiled/`, `environment-check.json` and `unprofiled-boundaries.json`. This is new analysis of the previous population, not ten additional runs.

## Graph expansion and application dominate Struo CPU

Inclusive share of Struo-process user CPU samples, excluding compiler/linker child processes. The denominator is 1,651 samples unchanged, 1,591 leaf and 1,577 core.

| Recognized call path | Unchanged | Leaf | Core |
| --- | --- | --- | --- |
| Graph expansion through `AnalysisEngine::expand_graph` | 38.89% | 36.71% | 39.32% |
| Applying expanded graphs through `DeferredState::apply_expansion` | 18.41% | 18.98% | 18.90% |
| Scheduler reconstruction through `BuildState::new`, included within application | 3.88% | 4.15% | 4.88% |
| CAS stream encoding | 10.12% | 9.37% | 8.94% |
| Output-cache `check_output` frames | 0.30% | 0.38% | 0.32% |
| Output-description frames | 0.24% | 0.31% | 0.25% |

All three profiles retain 110 expansions and 845 declared actions. The leaf trace reports the root deferred target 96 times, with another 14 resolver targets. Expansions emit 6,303 target records in total, including repeated declarations, not 6,303 unique targets. Starlark bytecode, allocation and serialization are prominent expansion descendants.

Inspection of the executed source confirms that each applied expansion clones the candidate graph and reachable set, clones graph-target values into a validation vector, validates the graph, validates keys, rebuilds `BuildState`, and rebuilds partial readiness. The profile directly samples those paths, including canonical-argument serialization/hashing, graph validation, reachability and scheduler reconstruction. Whole-graph work on each update is therefore a measured optimization target, not a claim that cache hits should bypass correctness checks. Preserve visibility, cycle/conflict, started-target and resource-budget validation in any replacement.

Remaining directory rematerialization is not the explanation: all three profiles materialize each directory exactly once, 548 unchanged, 546 leaf and 548 core. The output-cache verification frames are small in these user-CPU samples. That does not bound all filesystem/syscall/wait time or establish that every verification is cheap.

CAS stream encoding is a secondary hotspot even in the all-hit unchanged run. Sampled descendants are Zstd compression routines. Source inspection shows that the stream-ingest path may stage raw input and encode a local representation. Most sampled encoder call chains end at an async/blocking boundary, so these profiles do **not** establish which requests cause every encoding, whether it is redundant, or how much elapsed time an encoding-policy change would save. Do not disable integrity verification or infer cloud-transfer behavior from this local-store fixture.

## Leaf and core have different rebuild tails

The leaf trace has 841 hits and four misses: two build-script actions plus helix-term library and hx compilation. Its helix-term command takes 5.088 s and hx 0.475 s. The core trace has 837 hits and eight misses: helix-core, vcs, dap, lsp, view, tui, term and hx. Its command union is 8.653 s; helix-term takes 4.587 s and hx 0.429 s. Core's wider invalidation adds a longer rebuild tail after a similar pre-command delay.

Cargo timing data confirms the native controls compile 325 units, rather than reusing a prebuilt hx. Native helix-term library units take 6.11 s leaf and 6.00 s core; hx units take 0.59 s and 0.62 s. Those are different complete build schedules with instrumented timing, not isolated compiler-equivalence or compiler-speed experiments. They do not support blaming an unusually slow Struo helix-term invocation for this loss. Cache reuse saves dependency compilation, but graph/cache work consumes enough of that saving that both edits still lose in the retained comparison.

## Validation and limitations

`mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-87c02a0c-remaining-profile/analyze.py` reports:

```text
PASS: five builds, two output pairs, action/materialization counts and sampled CPU analysis
```

All five diagnostic builds succeed, with matching version/help output in both edit pairs. The checker regenerates trace boundaries, command unions, action counts, per-path restoration counts, CPU sample attribution and Cargo unit extraction. Binary and source hashes still match. No product code changed in this turn; the previous regression and test results are not new coverage of the profiler. No new semantic-edit/full-editor-equivalence claim is made; the preceding unchanged binary's semantic controls remain separate evidence. No failed profiler attempt or build is omitted.

The user-CPU sampler excludes kernel time and blocked/wait time; sample counts have finite precision and incomplete stack unwinds. Inclusive percentages overlap, especially scheduler reconstruction within application. The diagnostic does not promise that removing an observed CPU cost removes the same fraction of wall time. No p95, native parity, cloud speedup or measured next-optimization claim is supported.

The recommended next experiment is incremental graph application/validation with preserved contracts, measured against this same pinned baseline. Reducing repeated Starlark expansion/state serialization is another large target. Neither optimization is implemented here.

## Evidence and delivery

The run retains `profile.py`, `original-driver.py`, `source.patch`, `meta.json`, `environment-check.json`, `samples.jsonl`, `artifact-checks.json`, `validation.json`, `raw/`, all three symbolic stack exports, inclusive/self perf reports, compression stack examples, Cargo timing HTML, `unprofiled/`, `unprofiled-boundaries.json`, `analysis.json` and `analyze.py`. Analysis can be rerun offline from the symbolic exports without raw perf captures or the prepared fixture. Profiling requires the original prepared state and executable.

This diagnostic and the preceding optimizations remain local, uncommitted and unpushed. No new binary, optimization, animation or social post is shipped by this turn.
