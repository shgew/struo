# Helix warm leaf profiling

Warm leaf builds spend a median 0.902 seconds outside declared commands. Graph reload/validation and dependency-input assembly are measured CPU costs even though the graph never expands. These costs fit the roughly 0.849-second end-to-end gap against Cargo; no single function has been shown to account for that entire difference.

## Scope and pins

This is a read-only diagnostic of the existing unpublished metadata-frontier executable, SHA-256 `1f43d8e1c6aac3a257f02a47ebd3788196c7bd5778455ecb61336c26976591b6`, base `87c02a0c5ad04f8149206ea615d43a37ea9a4826` plus `source.patch`. No product source was changed or rebuilt. Helix revision `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, Rust/Cargo 1.100.1, hx/dev debug=0, grammar builds disabled, affinity 0–7, eight jobs/slots and Struo's 6-GiB scheduling budget remain unchanged. Native incremental defaults and Struo local execution state with a 2-GiB maximum remain enabled.

The original 20 warm leaf observations supply uninstrumented phase boundaries. Three additional cumulative novel leaf-edit pairs supply separate CPU profiles and Cargo unit timings, with alternating tool order. Both tools retain independent local compiler/output state; Cargo outputs remain outside the checkout. Dependencies are prefetched, OS cache is unflushed, and no competing compilation, rendering or profiling ran during capture. This is not a fresh-cache restore, cloud-cache, new cold-build, native parity or memory comparison.

The profiler records inherited user CPU at 99 Hz with 8192-byte DWARF stacks. It excludes kernel and wait time. Inclusive stacks overlap, call chains can be incomplete, and there are only 265 Struo-process CPU samples across the corrected three profiles. Percentages below describe that sampled user CPU, not wall time, compiler children or guaranteed optimization potential. Zero lost samples does not imply complete stacks.

## The original warm run spends 0.902 seconds outside commands

Each row is an independent median over the original 20 uninstrumented Struo sessions; medians need not sum exactly. Session clocks exclude process startup/exit outside the logged boundaries. The original end-to-end medians remain Struo 2.302512 seconds and Cargo 1.453583 seconds, a 1.58402 ratio of medians. These calculations add no benchmark observations.

| Session boundary, seconds | Median | Range |
| --- | --- | --- |
| Until settled-graph reuse is logged | 0.370070 | 0.360741–0.390721 |
| Before first declared command | 0.661198 | 0.627880–0.704639 |
| Union of declared command intervals | 1.402676 | 1.339627–2.243421 |
| Remaining gaps and tail | 0.231053 | 0.193687–0.494119 |
| Total outside command intervals | 0.901829 | 0.837852–1.151472 |
| Logged session | 2.287735 | 2.177479–3.141747 |

The four commands are two build-script executions and two rustc invocations. Their separate median durations are 1.785 ms, 1.621 ms, 1.002082 seconds for the helix-term library, and 0.388180 seconds for hx. Removing the extra build-script execution alone cannot explain the observed loss. Work can overlap commands; outside-command intervals do not measure all Struo CPU or an exact causal difference from Cargo.

## CPU profiles identify bookkeeping after graph reuse

Across three environment-stable captures, overlapping inclusive stack matches account for JSON work 61/265 Struo samples (23.02%), dependency-input assembly 36/265 (13.58%), settled-graph read/validation 28/265 (10.57%), scheduler initialization 13/265 (4.91%), and graph validation 11/265 (4.15%). These categories overlap and must not be added. JSON matches can occur in several operations and are not all attributable to loading one file. No output-check or CAS-stream-encoding frames were sampled; that does not prove zero cost.

Source inspection confirms that settled-graph reuse still decodes the snapshot, checks its loading/source/host evidence and validates the graph. The scheduler then constructs dependency/readiness state. Before checking a target's reusable outcome, it assembles dependency providers, digests and available-input maps, including cloning paths/merging transitive inputs. Those paths occur in the corrected CPU stacks. All three captures reuse the settled graph, expand zero rounds and run four commands. Reduce the cost of validated graph loading and dependency bookkeeping for unchanged targets before another expansion optimization; retain freshness checks, provider/action identity and resource admission.

Cargo unit timings contain three units per corrected observation: one build-script run, the helix-term library and hx. Cargo library durations are 1.43/1.39/1.42 seconds and hx durations 0.55/0.54/0.57 seconds. The corresponding Struo rustc intervals are 1.669/1.562/1.445 seconds and 0.556/0.549/0.531 seconds. Those instrumented observations do not establish isolated compiler-command equivalence or identical scheduling. They show no multi-second compiler regression sufficient to explain the earlier confounded captures.

Corrected profiled wrapper elapsed times, Cargo/Struo seconds, are 2.351/3.692, 2.237/3.448 and 2.312/3.295. Instrumentation and drift increase these observations versus the original benchmark. They are not pooled with its 20-pair statistics. Excluded re-primes take 2.049/5.549 seconds; unprofiled final source reverts take 1.992/1.887 seconds. Original acquisition and original state creation were not repeated or measured.

## Profiler environment changes invalidated the first attempts

Perf prepends directories to PATH and injects DEBUGINFOD_URLS, PERF_BUILDID_DIR and PREFIX. The first attempt therefore profiles graph replay/re-expansion rather than the ordinary warm path. Restoring PATH alone still fails the full-environment observation fingerprint; the second attempt's warm-path assertion stops capture. Both attempts and their outputs/logs remain in separate sibling run directories. Their timings and CPU attributions are excluded from the warm diagnosis.

The final runner restores the original PATH, removes the three added variables, and checks equality of the full direct/profiler child environments before timing. It exports only the equality result and variable names, not environment values. Each profiled Struo build must report settled-graph reuse, zero expansions, four commands and no changed observed environment. The retained helper metadata is subordinate to this verified capture classification.

## Validation and evidence

The corrected attempt completes ten builds and five matching version/help pairs, including its prime and final source revert. `analyze.py` checks those outputs, harness/source-patch hashes, the environment preflight, all 20 original warm boundaries, three stable warm traces, Cargo unit records and zero lost samples, and regenerates `analysis.json` offline. Source files are restored; the pinned executable remains unchanged. No new semantic-fixture, product-test, full-editor or full compiler-equivalence pass is claimed.

Retain both failed/confounded attempts when reviewing this run. Symbolic stacks, self/inclusive reports, session logs, exact harnesses, source patches, timing files and Cargo unit timelines are exported. Raw perf files contain stack-memory captures and remain local only. Wrapper child-resource deltas include perf and post-build executable checks, so they are not isolated compiler CPU or peak process-tree memory. Run `mise exec -- python3 analyze.py` from an extracted copy to recheck without the executable or original fixture.

No new product fix, commit, push or animation was produced. All evidence remains local and uncommitted on main. The next experiment should reduce the measured warm graph/dependency bookkeeping, then repeat the same warm-local benchmark.
