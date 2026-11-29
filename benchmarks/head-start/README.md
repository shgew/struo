# Head Start benchmarks

Head Start measures what Struo gives contributors to open source projects: faster feedback and reusable builds. This directory keeps the runners, pinned project adapters and evidence. Social videos are a presentation of that evidence, not a separate benchmark.

## Choose the experiment

| Question | Runner | What it measures |
| --- | --- | --- |
| What does a shared cache save on a fresh checkout, at different network distances? | `run.sh PROJECT` | Native and Struo builds, cold builds, edits, cache traffic, graph timelines and Git-history invalidation |
| Did a cache optimization help? | `compare.sh PROJECT BASELINE_BINARY PATCHED_BINARY` | Alternating Struo pairs over the same local and remote seed snapshots, then a native baseline |
| How do local edits compare with the native tool? | `warm-edit.sh PROJECT PREPARED_CHECKOUT NEW_RESULTS` | Independent seeded native/Struo states, no-op, first and successive leaf/core edits, optional semantic-edit and output-only controls |
| Where does the remaining time go? | A retained project diagnostic, such as the Mockito-Kotlin experiment | Traces and phase timings that explain a specific result; not a native-tool comparison unless that tool was measured |

The adapter contract and shared-cache method are in [AGENTS.md](AGENTS.md). Start with the [Helix adapter](helix/project.sh). Do not copy its Cargo settings into another ecosystem: select equivalent outputs, compiler settings and edit locations for that project's native build.

## Repeatable workflow

1. **Define the comparison.** Pin the upstream repository and full revision. Name the artifact, native command, toolchain versions, build profile, resource limits, dependency preparation and source edits. Record any differences before measuring. Preserve native incremental defaults, rather than disabling them to favor Struo.
2. **Prove the fixture.** Build both routes and check the resulting artifact or behavior. A comment edit measures invalidation, not semantic correctness. Add a real behavior change and a revert when evaluating incremental reuse; compare their observable results with a clean build. Mark unsupported controls explicitly.
3. **Smoke-test.** Use one round and a small history window. Check commands, cache hits/misses, source changes and output validation. Smoke timings are not performance claims.
4. **Measure on an idle host.** Run one benchmark at a time, with no compilation, rendering or profiling alongside. Fetch dependencies, build seed states and restore snapshots outside the timer. Keep independent tool caches and the same working path within a snapshot experiment. Alternate tool order within pairs; record departures from this design.
5. **Retain and review.** Keep every sample, outlier, failure, command, source patch and validation result. Explain wins and losses. Rerun after a harness correction into a new results directory, without silently replacing old evidence.
6. **Present only supported claims.** Use the [social format](../../socials/head-start/AGENTS.md) only when requested. Link the exact retained run. Unreleased binaries stay labeled unpublished; compiler-only improvements are not Gradle, Xcode or whole-project speedups.

## Scenario vocabulary

Keep these states separate in both tables and video labels:

- **Cold:** no reusable build outputs or action cache. Say whether toolchains and fetched dependencies are already present.
- **Fresh shared-cache restore:** a fresh checkout with empty local outputs/cache and a seeded shared cache. Restore the same remote seed before each observation.
- **Warm no-op:** an unchanged checkout with its previous outputs and compiler state.
- **Warm first edit:** one edit applied to an independently restored, built seed.
- **Warm edit sequence:** successive edits retaining each tool's own state. Do not present these as independent cold-start observations.
- **Output-only local:** outputs/receipts remain but compiler state is absent. This is neither compiler-warm nor a shared-cache restore.
- **Semantic change and revert:** execute the changed artifact, verify the expected result, revert the edit and verify the original result.

Use at least a leaf edit and a widely depended-on edit. Include dependency, compiler-option and removed-source correctness controls when changing state compatibility or reuse. State which controls the chosen harness actually implements; successful timing alone does not prove safe reuse.

## Commands

Run from the repository root through mise. Use absolute binary paths and a new results destination. These are example parameters, not results.

```sh
# Shared-cache matrix. Three rounds are the runner default, suitable for exploration.
STRUO_BINARY=/absolute/path/to/struo \
STRUO_SOURCE_REVISION=FULL_STRUO_COMMIT \
STRUO_BUILD_ORIGIN='release artifact or exact local build command' \
RESULTS_DIR=/absolute/path/to/new-results \
RUNS=3 PROFILES='loopback:0:0 rtt-10ms:10:0 rtt-50ms:50:0 rtt-150ms:150:0 office:20:1000 home:40:200' \
mise exec -- benchmarks/head-start/run.sh helix

# Local-state comparison. Prepare the pinned checkout with setup() once first.
STRUO_BINARY=/absolute/path/to/patched-struo \
BASELINE_STRUO_BINARY=/absolute/path/to/baseline-struo \
STRUO_SOURCE_REVISION=FULL_PATCHED_COMMIT \
BASELINE_SOURCE_REVISION=FULL_BASELINE_COMMIT \
STRUO_BUILD_ORIGIN='exact patched build command' \
BASELINE_BUILD_ORIGIN='exact baseline build command' \
RUNS=20 mise exec -- bash benchmarks/head-start/warm-edit.sh \
  helix /absolute/path/to/prepared-helix /absolute/path/to/new-warm-results
```

`warm-edit.sh` requires tracked setup changes and the exact upstream revision at HEAD. It copies the input into disposable state and never builds in the supplied checkout. Set `WARM_EDIT_COMMENT_PREFIX` for languages that do not use `//`. Its optional behavior and compiler-state-removal hooks are documented in the runner. It does not shape network traffic, and currently captures rustc provenance as well as the adapter's native version; other ecosystems must retain their additional compiler/runtime versions too.

`compare.sh` writes `PROJECT/cache-optimization` and refuses existing results or `benchmarks/head-start/.state/compare-PROJECT` state. Before repeating it, archive the results and move or remove that disposable comparison state. `run.sh` defaults to `PROJECT/results`, also refuses existing evidence, and accepts `RESULTS_DIR` for a new destination. Keep disposable state out of retained run directories.

## Evidence contract

Store each new retained experiment under `PROJECT/runs/YYYY-MM-DD-SHORT_STRUO_REVISION-EXPERIMENT/`, or preserve its existing published path. Never relabel historical results as measurements of newer code. Existing runs have different JSON layouts; keep their original schemas and link the files from a run README instead of rewriting the evidence.

Every retained run needs:

- **Identity:** UTC date, upstream URL and full revision, exact Struo source revision plus dirty-source patch if applicable, binary SHA-256, build mode and build command/artifact origin. A source revision alone does not identify a locally modified executable.
- **Environment:** OS, architecture, CPU model/count, visible and container-limited memory, native/compiler/runtime versions, resource limits and relevant environment overrides. Keep credentials and unrelated environment variables out of evidence.
- **Workload:** selected target/artifact, native and Struo commands, setup patch, dependency versions/checksums, edited file and exact edit per round, and the cache/compiler-state policy for each tool.
- **Observations:** raw end-to-end elapsed times with tool/scenario/profile/round, execution order, exit status, stdout/stderr and available session/proxy logs. Record validation outcomes separately from timed builds.
- **Derived results:** sample count, median, range, optional build p95, paired ratios when the design is paired, and the command that regenerates the summary.
- **Scope:** known differences, failed attempts, missing controls and what the experiment cannot establish. Diagnostic traces collected separately must not be mixed into the timed population.

Use `meta.json`, `summary.json`, raw samples/logs and `RESULTS.md` from the selected runner. Add missing provenance or validation evidence alongside them, clearly identifying what the runner collected automatically and what was checked separately. Preserve the executed harness and project adapter, or their exact revision plus patch. The warm-edit runner already captures both.

### Statistics and network labels

- Report sample count beside every statistic. Use at least 20 observations per cell for an **exploratory nearest-rank build p95**. Fewer observations support smoke or diagnostic descriptions, not a tail-latency claim. Twenty samples do not establish parity, equivalence or production p95.
- Keep **build p95 in seconds** separate from **cache-request p95 in milliseconds**. The shared-cache summarizers currently report request p95, not build p95. State whether request percentiles pool requests or summarize per-run percentiles.
- Keep ratios of medians separate from medians of paired ratios. Report the method rather than calling either one a guaranteed speedup.
- Record configured RTT in milliseconds and bandwidth in Mbit/s, plus measured request count, connection count and bytes uploaded/downloaded. Zero bandwidth means unlimited, not zero throughput.
- The proxy shapes cache HTTP traffic at application level, including a request delay and a new-connection delay. It does not emulate TCP/TLS, loss, jitter, dependency downloads or an entire user's Internet connection. Labels such as “home” are illustrative profiles, not measured household performance.
- Git-history replay estimates graph invalidation from changed paths and dependencies. It is not a measured rebuild for every historical commit. Show the pinned history window and distinguish graph effects from measured build time and critical-path timing.

## Run report format

Use the following sections in each run's README or generated report, with links to the evidence above:

1. **Question and scope:** artifact, scenario and whether this is a published-release comparison or an unpublished diagnostic.
2. **Pinned inputs and reproduction:** revisions, toolchains, setup, commands and host.
3. **Results:** all measured cells, sample counts, median, eligible build p95, network parameters and paired ratios where available.
4. **Correctness:** checks actually executed, their outcomes and unsupported cases.
5. **Interpretation and limitations:** where Struo wins, where it loses and which differences prevent a parity claim.
6. **Evidence:** metadata, samples, logs, source/harness patches, validation and summary regeneration.

Before reusing a number in a social post, check that its scenario, profile, binary and sample population match the linked run. Render only after measurement finishes. A graph animation may replay measured events or illustrate history-derived invalidation; label which it is and do not invent native action timings.

## Harness checks

```sh
mise exec -- node --test benchmarks/head-start/*.test.mjs
```

These tests check the harness, proxy behavior, statistics and evidence retention. They do not replace a real project run or its output validation.
