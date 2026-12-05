# Helix warm-local edits with metadata-frontier Struo

Struo wins all 20 unchanged and core-edit pairs, but loses all 20 leaf-edit pairs. Median leaf time is 2.303 seconds versus Cargo's 1.454 seconds. Warm edits reuse the settled graph without expansion callbacks, so the metadata-frontier fix does not remove the remaining leaf-path overhead.

## Question and scope

Rerun warm local editing with the exact release-mode executable from the preceding metadata-frontier cache-restoration experiment. This population retains each tool's independent compiler/output state across cumulative novel edits. It has no shared-cache restoration, fresh checkout per sample, remote cache or network shaping. Keep these observations separate from the five-round fresh-checkout results.

The executable is an unpublished base-plus-patch build, base `87c02a0c5ad04f8149206ea615d43a37ea9a4826`, SHA-256 `1f43d8e1c6aac3a257f02a47ebd3788196c7bd5778455ecb61336c26976591b6`. Its source and test/doc patches are retained. This is not a build of current main or a published release. No new product change, compilation or product-test pass is claimed in this run.

## Pinned inputs and reproduction

Helix revision `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, hx/dev debug=0, default features, automatic grammar builds disabled, Rust/Cargo 1.100.1, affinity 0–7, eight jobs/slots and Struo 6-GiB scheduling budget match the preceding fixture. Native incremental defaults remain enabled. Struo explicitly enables local execution state with a 2-GiB maximum. `meta.json` records versions, CPU/memory, environment overrides, commands, source hashes and source-patch identity.

The runner continues the retained independent local states from `334dffb7-isolated-warm`, re-primes both tools, then starts new sample populations. Cargo's target directory remains outside the shared checkout, avoiding the earlier output-isolation confound. Struo retains its own output/compiler state. The new leaf/core comment strings and five semantic prefixes do not reuse the preceding experiments' exact edited sources. Source checkout, acquisition and original seed creation were not repeated or measured. OS cache is unflushed; no competing build, profiling or rendering ran during measurement.

The excluded re-prime takes Cargo 2.913542 seconds and Struo 7.101942 seconds. Struo's prime reports 21 expansions, 845 hits and no declared commands. These are existing-state re-primes, not cold-build or original acquisition costs. Do not combine this Struo prime with the preceding fresh-store experiment's 58.908-second original seed cost.

The runner uses 20 alternating pairs per no-op, cumulative leaf and cumulative core population, restoring the original source once after each edit population. It then executes five unique semantic changes and five reverts. Timers cover builds only; source edits, output validation and immediate session-log capture happen outside the timer. Each tool retains its own state; no snapshot resets happen between observations.

Exact commands live in `meta.json` and each raw timing file. Run through `mise exec -- python3 run.py` only with a new results directory and the prepared original state/binary at the recorded paths. The retained runner refuses an existing samples file. It also reads source hashes from the adjacent metadata-frontier run's metadata, available in that experiment's evidence bundle. The old state history is part of this warm continuation, not a portable fresh-seed recipe. `original-driver.py` preserves the helper implementation used during execution.

## Results

All times in seconds. The p95 values are exploratory nearest-rank statistics over 20 observations, not population tail estimates or equivalence evidence.

| Population | n/tool | Cargo median [range] | Struo median [range] | Struo/Cargo ratio of medians | Cargo / Struo p95 |
| --- | --- | --- | --- | --- | --- |
| Unchanged | 20 | 0.087973 [0.082227–0.120376] | 0.011140 [0.009390–0.014149] | 0.12663 | 0.109928 / 0.012430 |
| Cumulative novel leaf edit | 20 | 1.453583 [1.415958–1.686323] | 2.302512 [2.189809–3.154519] | 1.58402 | 1.489753 / 2.777472 |
| Cumulative novel core edit | 20 | 2.407322 [2.178510–3.275560] | 1.629042 [1.522709–2.447659] | 0.67670 | 3.135023 / 2.015276 |
| Leaf source revert | 1 | 1.470762 | 2.334087 | 1.58699 | Not estimated |
| Core source revert | 1 | 3.643769 | 1.743718 | 0.47855 | Not estimated |
| Novel semantic change | 5 | 1.616438 [1.490744–1.839269] | 1.414607 [1.360184–1.528943] | 0.87514 | Not estimated |
| Semantic revert | 5 | 1.527508 [1.501615–1.804614] | 0.933617 [0.898968–0.967816] | 0.61120 | Not estimated |

Median paired Struo/Cargo ratios are unchanged 0.12089, leaf 1.59693 and core 0.69609. Struo wins 20/20 unchanged and core pairs, 0/20 leaf pairs, 5/5 semantic-change and semantic-revert pairs, and the core revert; it loses the leaf revert. Its leaf median is 58.40% higher than Cargo's; its core median is 32.33% lower. Ratios of medians and medians of paired ratios answer different questions.

All 20 unchanged builds use the receipt and spawn no declared commands. All 40 leaf/core edit builds reuse the settled graph with zero expansions. Leaf builds run four commands with four misses and two reported hits; core builds run two commands with two misses and ten reported hits. These warm logs contain fewer per-action completions than the full 845-action graph, so do not treat their hit counts as full-graph statistics. Semantic changes run three commands; semantic reverts run none. The new metadata traversal occurs during the prime, not these warm edit builds.

## Correctness and limitations

All 146 builds succeed, including both prime observations, and all 73 version/help pairs match. The five semantic fixtures change the version prefix, then revert it and execute the restored binaries. All 73 Struo session logs are captured before session retention can remove them. Source files are restored afterward; the binary and recorded production-source hashes remain unchanged.

`check.py` independently recomputes summaries, ranges, eligible p95 and paired ratios, checks all statuses/output pairs, verifies unique cumulative edits and semantic prefixes, checks the retained harness/source-patch hashes, and validates receipt/settled-graph/expansion/command counts. It runs on an extracted bundle without the prepared state or executable.

These observations show current warm behavior, not the causal warm speedup of this one metadata patch: no before-fix executable was remeasured in this population, and prior experiments differ in code and state history. No full-editor equivalence, byte-identical output, complete compiler-command equivalence, peak-memory comparison, dependency/compiler-option/removed-source control, cloud-cache or new cold-build result is claimed. There are no failed timed samples or corrected benchmark attempts in this run. No animation was regenerated.

## Evidence and delivery

`run.py`, `original-driver.py`, `meta.json`, `source.patch`, `tests-docs.patch`, `setup.patch`, `struo.toml`, `samples.jsonl`, `raw/`, `summary.json`, `validation.json`, `check.py` and `check.json` retain the executed method and observations. Run `mise exec -- python3 check.py` to verify them offline. All new evidence remains local, uncommitted and unpushed on main; the production patch has not changed during this rerun.
