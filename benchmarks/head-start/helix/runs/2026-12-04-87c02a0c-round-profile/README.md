# Helix expansion-round diagnostics

The leaf diagnostic identifies repeated metadata-resolution callbacks as the dominant expansion evaluation cost. Walking known active branches before requesting another batch reduces metadata callbacks from 95 to six, and their measured evaluation time from 7.054 to 1.982 seconds. These are instrumented single observations, not benchmark statistics or a native-parity result. The adjacent metadata-frontier experiment measures uninstrumented wall time separately.

## Question and method

One fresh-checkout leaf build per variant uses the original same-orb filesystem-store seed, prefetched dependencies, empty local output/compiler state, native incremental defaults and an unflushed OS cache. Helix revision is `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, Rust/Cargo 1.100.1, hx/dev debug=0, grammars disabled, affinity 0–7, eight jobs/slots, Struo scheduling budget 6 GiB. The inherited fixture/setup details and exact source patch are in each variant's metadata JSON. Seed creation, setup, prefetch, restoration of the seed and executable validation are outside the timer. This is not cloud cache or a warm-local edit.

Temporary, generic instrumentation times context preparation, callback evaluation, conversion of returned values and deferred-output resolution separately for every callback. Starlark TimeFlame records function stacks within callback evaluation. Its stack times round to integer milliseconds and inclusive values overlap; they are not CPU sample shares, complete wall-time attribution or compiler timings. File writing, profile extraction, heap teardown and graph application are not covered by those four phase clocks. No competing build/render/profiling ran during either observation.

Instrumentation is retained as a patch for reproducibility but removed from production source before compiling the uninstrumented benchmark candidate. Both diagnostic executables are unpublished release builds, base `87c02a0c5ad04f8149206ea615d43a37ea9a4826` plus each recorded source patch. Their exact SHA-256 checksums are in `leaf-before-meta.json` and `leaf-after-meta.json`. The before build includes the earlier selective-lowering candidate; the after build adds metadata-frontier traversal. A fresh fetch still found main at `4253b4c495a222378c1782216b631635d8a2f28a`; these are base-plus-patch binaries, not exact-main or released binaries. The previously published settled-graph, recency and receipt fixes are ancestors of the base, not pending changes omitted from this run.

## Observed expansion phases

Each number is the sum of per-callback measured seconds in one instrumented build, except call counts.

| Callback phase | Before | After |
| --- | --- | --- |
| Metadata callbacks | 95 | 6 |
| Metadata context preparation | 0.451 | 0.037 |
| Metadata evaluation | 7.054 | 1.982 |
| Metadata returned-value conversion | 0.240 | 0.082 |
| Metadata deferred-output resolution | 0.144 | 0.065 |
| Lowering callbacks | 14 | 14 |
| Lowering evaluation | 1.192 | 0.979 |
| Definition-completion callbacks | 1 | 1 |
| Total expansion callbacks | 110 | 21 |

Whole instrumented builds take 27.677 and 15.085 seconds. These wrapper observations include instrumentation overhead and must not be pooled with the uninstrumented benchmark or interpreted as its speedup. The before TimeFlame stacks include 2.443 rounded seconds inside graph solving, 0.656 in version parsing and 0.429 in registry-candidate materialization; inclusive stacks overlap. Metadata observation/validation itself remains necessary. Individual round clocks, stacks and top-function tables are retained, including frames too short to survive millisecond rounding.

The source confirms that the previous solver returned at its first unavailable metadata request, batching only names already pending, then restarted resolution on the next callback. It did not continue through other known active branches to expose their missing dependencies. The fix collects registry requests while visiting those branches, returns one source's batch at a time and still requests missing metadata before declaring success or backtracking past an incomplete branch. Git/directory acquisition, optional-feature activation, candidate selection, lock pins and configured work/observation limits remain in place. It does not prefetch all lockfile entries or dependencies of unselected historical versions.

## Correctness and failures

Both observations succeed and have identical version/help output, 845 declared action identity/digest multisets, 841 hits and four misses. The analyzer checks each expansion has its corresponding phase/stack record and verifies 110 before versus 21 after. Executable outputs match the pinned prior benchmark too. No whole-editor or complete compiler-command-equivalence claim is made.

A new regression demonstrates discovery beyond known branches while retaining a lock pin, excluding an optional dependency and an unselected candidate, preserving its inputs and completing selection after observing the batch. It fails on the previous solver: the first request contains only `missing`, and the next attempt still needs metadata. It passes after the fix, along with all 160 Cargo prelude tests. The first draft of this fixture used a top-level Starlark loop unsupported by the test dialect; that parse failure is retained separately from the valid before-fix regression failure. The initial diagnostic build had two instrumentation-only Rust type/conversion errors; those build logs and the corrected build are retained. Neither failed attempt is part of measured timings.

## Reproduction and evidence

`profile.py` uses `original-driver.py` for the immutable fixture, fixed working path, exact commands and leaf edit. It requires the prepared original fixture and pinned profile executables, and refuses an existing per-variant directory. Apply the retained instrumentation to the exact source variant and build through `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 8`. Never render or compile while collecting profiles.

Run `mise exec -- python3 analyze.py` to independently regenerate `analysis.json` from an extracted copy without the fixture or executables. Raw outputs, session logs, all per-round phase clocks and TimeFlame stacks, source patches, executable checksums, failed-attempt logs and validation are retained. Both profiler builds and the fix remain local and unpublished; no animation was regenerated.
