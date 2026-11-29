# Rejected relative membership key trial

The optimized baseline is `2e89f141b19d276e0ee547947971224b31c9c59f`, including lazy scoped-prelude reuse and admitted output compression. On 15 traced unchanged Jest A/A pairs, the baseline-side medians were 573.8 ms wall, 148.2 ms live host commands, 125.5 ms portable input hashing across two calls, and 106.5 ms dependency expansion across four calls. The discovery graph reload took 55.9 ms. These events are not all disjoint. Runner probes were left alone.

The candidate shortened just the portable hasher's deduplication keys, from absolute to workspace-relative lexical paths. Walk order, canonical-path deduplication for file contents, and all filesystem operations remained unchanged. Adversarial review found no blocker for paths produced by the walk; Windows was source-reviewed, not executed. The same 45 test-capability Shellspec examples passed before and after. All portable fingerprints matched in the traces. Hashing fell from 126.2 to 125.4 ms in 15 A/B pairs (−0.4 ms paired, 4 losses), while wall time fell from 577.9 to 577.5 ms (−0.4 ms paired, 7 losses). The hashing change was smaller than the +0.6 ms paired drift in the identical-binary A/A control.

| Scenario | Baseline | Candidate | Native | Paired delta vs baseline | Losses vs baseline / native |
| --- | ---: | ---: | ---: | ---: | ---: |
| Jest edit | 806.8 / 817.4 | 802.4 / 812.0 | 183.8 / 186.4 | −3.5 | 6 / 20 |
| Jest unchanged | 570.2 / 575.2 | 569.0 / 573.3 | 182.5 / 184.2 | +0.04 | 10 / 20 |
| Vitest edit | 788.6 / 798.1 | 790.2 / 799.6 | 232.1 / 234.4 | −0.2 | 9 / 20 |
| Vitest unchanged | 538.8 / 542.7 | 537.3 / 543.0 | 230.1 / 234.4 | −1.2 | 8 / 20 |

Times are median / exploratory nearest-rank p95 in milliseconds, with 20 rounds per scenario. The pinned Jest 30.5.2 and Vitest 4.1.11 fixtures check all 64 normalized and native cases, identical Struo adapters, and expected edit misses and unchanged hits. Native reruns the tests and does not produce a portable manifest. The patch was not kept: it did not improve the chosen unchanged Jest workload beyond control drift.

[Raw evidence](raw.tar.gz) includes the source and binary pins, exact patch, both phase runs and the whole-command run, harnesses, samples, and validation logs. Both builds used `CARGO_PROFILE_RELEASE_DEBUG=0 mise exec -- cargo build --locked --release -p struo-cli -j 6`; the whole-command comparison used `run.mjs … 20 --cli-only`.
