# Rejected ordinary-input cache

Generalizing the existing merged definition-input cache to ordinary and role dependencies did not improve this warm-local Helix comparison. The candidate loses all 20 leaf pairs. Its leaf median is 2.407192 s versus Cargo 1.759405 s, a 36.82% loss. The implementation was removed in favor of a narrower allocation experiment.

Each main cell has 20 alternating Cargo/Struo pairs. The previous executable supplies baseline blocks before and after the candidate; the blocks are sequential, not randomized Struo A/B pairs.

| Population | Cargo before | Struo before | Cargo candidate | Struo candidate | Cargo after | Struo after |
| --- | --- | --- | --- | --- | --- | --- |
| Unchanged | 0.093113s | 0.011339s | 0.087958s | 0.010242s | 0.085901s | 0.010409s |
| Novel leaf edits | 1.756256s | 2.391237s | 1.759405s | 2.407192s | 1.684524s | 2.321429s |
| Novel core edits | 2.613288s | 1.457147s | 2.587997s | 1.517402s | 3.278699s | 1.683465s |

Raw leaf time worsens 0.67%/3.69% against the before/after brackets. Native controls shift +0.18%/+4.45%; normalized leaf ratios worsen 0.49% against before and improve 0.72% against after. These mixed normalized results do not establish an end-to-end gain. Core normalized ratios worsen 5.15%/14.19%. No-op receipts bypass the changed merge path.

Post-replay-to-first-command leaf medians are 271.020/256.556 ms in the brackets versus 315.944 ms in the candidate. Outside-command medians are 715.819/688.317 ms versus 771.096 ms. These independent elapsed medians do not sum and are not isolated function CPU timers. Candidate leaf exploratory nearest-rank build p95 is 2.655508 s, versus 2.511970/2.575046 s in the brackets.

All 120 main edit observations reuse derived and settled graphs with zero expansions, executing four leaf or two core commands. All 60 no-ops reuse receipts with zero commands. Canonical graph hashes, target counts and schemas match. The checker verifies 438 successful builds, 219 matching version/help pairs, 15 semantic changes and 15 reverts. Run `mise exec -- python3 verify.py` for offline verification. Live source checks intentionally no longer match after removing this rejected implementation.

Excluded prime costs, n=1/tool, Cargo/Struo: before 2.799939/0.650969 s; candidate 2.636640/7.588084 s; after 2.874252/4.311490 s. Original dependency acquisition and compiler-state creation were not repeated. `cache-gc.json` records one pre-comparison local collection from 7,896,104,302 to 5,368,256,671 bytes, reclaiming 2,527,847,631 bytes. Each block re-primes afterward. Timed builds retain the existing uncapped CAS setting and 2-GiB local execution state. This is local warm state, not cloud cache, cold-clean or fresh-restoration evidence.

Helix revision 1a3fdfda6dfdda4567af6093a6249bb2bb422fc6, Rust/Cargo 1.100.1, hx/dev debug0, disabled grammars, independent native/Struo compiler states, native incremental defaults, affinity 0–7, eight jobs/slots and 6-GiB Struo scheduling budget remain pinned. Dependencies were prefetched and OS cache unflushed. No competing compilation, rendering or profiling ran during timing. Source patches and normal executable hashes match the initial sibling experiment; its test results apply to this source.

Static inspection of the complete 826-target cached graph found 304 nonempty ordinary/role lists, 283 distinct full lists and 21 repeated full lists. The grouping scheme still has 503 repeated chunks among 1,067 chunks. This limits full-list reuse but does not isolate the cause of the timing loss.

`path-sets.json` retains 255 ordinary dependency input sets reconstructed from 777 indexed target outcomes after this comparison, 570,702 incoming path rows and 129,532 distinct resulting paths across sets. `verification/src/main.rs`, `Cargo.toml`, `Cargo.lock` and `path-union-probe.log` retain a separate allocation diagnostic. Twenty alternating-order repetitions compare original merging with max-incoming-map reservation; surrogate 34-byte values and final ordered maps match independently derived results. The retained run totals are 0.330016/0.294328 s for borrowed maps and 0.408821/0.390221 s for owned maps. These are diagnostic totals across all sets/repetitions, not build times or native-tool speedups. They motivate the narrower experiment and do not prove an application gain.

No full-editor, compiler-equivalence, new dependency/option/removed-source, full-workspace, ShellSpec, all-target Clippy, macOS or peak-memory result is claimed. No animation or shipping occurred.
