# Reuse complete definition-input lists

Targets with the same ordered definition dependencies now reuse the fully merged, sorted inputs through the existing budgeted cache. The warm-local rerun still loses all 20 leaf pairs. Its leaf/Cargo ratio improves 2.67–3.87% against baseline brackets, but unchanged builds improve by a similar amount despite bypassing the changed code. These measurements do not isolate an end-to-end speedup from the patch.

## Change and correctness

Keep the existing partial-group fallback for different dependency lists. Cache both partial and complete lists as sorted vectors, accounting for their retained strings and entries through the resource pool; eviction and admission failure remain supported. A complete hit avoids remerging the groups and sorting an unordered map. Read each dependency edge for reader lifetime and action-digest order even on a complete hit. Do not share normal/role inputs between targets. Definition inputs retain precedence over normal/role inputs, with later definition edges winning overlaps. Early/incomplete dependencies bypass reuse.

Extend the existing repeated-definition test with different normal dependencies per target. It checks exact inputs, overlapping-path precedence, materialization flags, ordered digests, subsets, reversed lists and eviction at a 1-byte or 1-MiB cache budget. The partial-definition test still rejects incomplete reuse. No cache schema, action identity, target-kind contract, public API or resource policy changes.

## Pins and reproduction

Both executables are unpublished local release builds on [87c02a0c](https://github.com/tuist/struo/commit/87c02a0c5ad04f8149206ea615d43a37ea9a4826), plus retained patches. Fetched origin/main is [3df0e9ad](https://github.com/tuist/struo/commit/3df0e9ade749245ea9c2b6a2b4f357e043957f13). These are controlled continuations of the preceding optimization, not exact latest-main builds or tagged releases.

- Baseline executable SHA-256: `73cb16ceea4f1f56ccecef1c547bc72fdbb3668bbfde76e8b828c5b602fcf0c7`, the preceding cached-input ownership candidate.
- Candidate SHA-256: `f63ee8f021e3e7557bbca6b2316215e6867ffbc18e60c0b074c8e2941d73258d`.
- Build: `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 4`.
- `baseline.patch` and `source.patch` reconstruct each executable's source on the base; `change.patch` isolates this turn's change. `pins.json` hashes the candidate checkout and both binaries. Each phase checks the unchanged checkout, including when executing the older baseline binary; those checkout hashes do not describe baseline source.
- Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`; Rust/Cargo 1.100.1; hx/dev debug=0; automatic grammars disabled; affinity 0–7; eight jobs/slots; 6-GiB Struo scheduling budget, not an RSS cap.
- Independent warm native/Struo output and compiler states; native incremental defaults; Struo local execution state enabled, maximum 2 GiB. Dependencies prefetched, OS cache unflushed, local cache only. No competing compilation, profiling or rendering during timing.

`run.py before`, then `candidate`, then `after`, through mise, each runs an excluded prime and 20 alternating native/Struo pairs for unchanged, cumulative novel leaf and cumulative novel core edits. Source-revert pairs and five semantic changes/reverts follow. All phases use unique edit prefixes. Rerunning requires the retained warm states, exact executables and a new evidence destination/prefix, not just a clean checkout. Original acquisition, setup, tool downloads and seed creation were not remeasured.

## Results

Main cells have 20 observations per tool. All medians are seconds.

| Warm population | Before Cargo | Before Struo | Candidate Cargo | Candidate Struo | After Cargo | After Struo |
| --- | --- | --- | --- | --- | --- | --- |
| Unchanged | 0.086379 | 0.010600 | 0.079585 | 0.009495 | 0.084209 | 0.010360 |
| Novel leaf edit | 1.868481 | 2.823495 | 1.820047 | 2.676817 | 1.708209 | 2.613519 |
| Novel core edit | 2.516277 | 1.772910 | 2.260861 | 1.556871 | 2.708602 | 1.845953 |

Candidate wins all unchanged/core pairs and loses all leaf pairs; both baseline brackets do the same. Candidate Struo/Cargo ratios of medians are 0.119307, 1.470741 and 0.688619; median paired ratios are 0.119494, 1.498471 and 0.683709. Candidate leaf ranges are Cargo 1.506894–1.990946 and Struo 2.470345–3.111841 seconds. Summaries retain all ranges and exploratory nearest-rank p95 values for the 20-observation cells; these are not production tail estimates.

Candidate leaf time is 5.19% below the first baseline but 2.42% above the last. Cargo controls are 2.59% faster than before and 6.55% slower than after. The leaf ratio therefore improves 2.67%/3.87%, while unchanged ratios improve 2.78%/3.03% without exercising this change. Core raw Struo time improves 12.19%/15.66%, but native controls improve 10.15%/16.53%; the normalized core result lies between the brackets. Sequential brackets and native controls do not isolate the patch from host drift. No native-parity or reliable causal speedup claim follows.

All 120 main edit observations reuse the settled graph with zero expansions, running four leaf commands or two core commands. All 60 no-ops reuse the receipt without commands. Median leaf time outside declared commands is before 1.080457, candidate 0.996165 and after 0.983343 seconds. Pre-command medians are 0.798054/0.754699/0.728030 and command-union medians 1.727140/1.685164/1.609226. Independent component medians are not additive; elapsed gaps are not CPU attribution. No new CPU profile or memory measurement was collected.

| Candidate controls, seconds | n/tool | Cargo | Struo |
| --- | --- | --- | --- |
| Re-prime, excluded | 1 | 2.483020 | 8.348573 |
| Leaf source revert | 1 | 1.614344 | 2.325381 |
| Core source revert | 1 | 2.261374 | 1.566283 |
| Semantic change | 5 | 1.540033 | 1.360692 |
| Semantic revert | 5 | 1.565602 | 0.932348 |

Before/after excluded primes cost Cargo 3.556564/2.280622 and Struo 3.103353/4.786040 seconds. Before runs four declared commands with zero expansions; candidate runs 21 expansions and 845 hits without commands; after runs zero expansions and 845 hits without commands. Retain these costs separately from steady-state timings. All other control timings remain in the raw evidence. Baseline-after semantic controls cross the interruption below and serve as correctness checks, not a performance comparison.

## Disk stops and storage changes

Retain the initial link failure with linker SIGBUS and the lint failure with explicit ENOSPC. Both commands succeed on unchanged source after freeing disposable build artifacts. The first benchmark then stops at its 800-MiB safety threshold after 81 successful builds, 40 complete output pairs and one unpaired Struo observation. Keep it under `attempt-disk-guard/`, with its executed harness and patches; do not pool it with the replacement population.

Before replacement timing, archive inactive cache-restoration seed/output data, compare both archives with their originals using `tar --zstd -df`, and retain the archives under `.amp/in/helix-runtime-archives`. Keep their source checkouts and logs. Relocate inactive historical binaries with symlinks and move the active local cache from the root volume to the workspace volume, retaining its original logical path and contents. All three replacement main populations use that layout. `storage-layout.json` records archive checksums and destinations. Comparisons with earlier runs cannot isolate this patch across that storage change.

After all main populations finish, the workspace disk guard pauses baseline-after at 139 builds, after Struo's fourth semantic change but before its Cargo counterpart. Relocate inactive diagnostic files with symlinks, then run retained `resume-controls.py` to complete only the seven missing control builds. No main observation is repeated, overwritten or removed. Semantic pair four spans the pause; `after/resumption.json`, the original stopped log and the continuation log preserve that boundary. Active compiler states/cache contents remain intact, and sources return to their original contents.

## Verification and evidence

Fresh release graph-analysis tests: 290 passed, zero failed, seven ignored. Strict release CLI Clippy, formatting and diff checks pass. No root Tuist configuration exists. No full-workspace, ShellSpec, all-target Clippy, macOS, full-editor, full compiler-equivalence or dependency/compiler-option/removed-source control result is claimed.

The replacement population completes 438 successful builds, 219 matching version/help pairs and 15 semantic changes plus 15 reverts. Retain all 219 session logs and the first attempt's 81 successful builds/41 session logs separately. No timed build failure or outlier was discarded. Binary/source hashes remain pinned, the source patch remains unchanged, and fixture sources are restored.

Run `check.py before`, `check.py candidate`, `check.py after` and `compare.py` through mise to verify outputs, edit histories, all main summaries, traces, the partial attempt and the control continuation without the fixture or executables. `verification/`, exact drivers, raw samples, patches, metadata and source checks retain provenance. No new commit, push or animation. The optimization remains local; the warm leaf loss remains unresolved.
