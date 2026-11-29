# CMake release control after the graph updates

The [raw paired matrix](discovered-aa.json) uses the same optimized Struo executable at `74a9f73b51c7495c95042c98640c03c96a9fb889` in two isolated lanes against native CMake/Ninja. Both lanes use discovered zlib 1.3.1 with examples disabled and build the shared and static libraries. The Struo binary was built with `cargo build --release`, LTO disabled, and 16 codegen units. These are medians and exploratory nearest-rank p95s, in milliseconds, from 24 paired rounds per scenario.

| Scenario | Struo A | Struo B | Native |
| --- | ---: | ---: | ---: |
| No-op | 63.47 / 66.47 | 63.29 / 65.36 | 2.39 / 2.73 |
| Warm edit | 108.74 / 110.55 | 108.92 / 111.12 | 31.77 / 32.87 |

The second Struo lane won 12 of 24 pairs in each scenario. Native won all 48 rounds against both Struo lanes. Independent validation recomputed the statistics, verified the identical Struo binary digests, and checked the expected library value in every timed, seed, and revert build. The table is a current baseline, not a measurement of an individual graph change.

The [four separate process and filesystem traces](process-and-filesystem-traces.tar.gz) are not timed samples. Both idle traces show the same three Ninja discovery queries, one CTest discovery query, CMake and Ninja version probes, and the exported-tree driver, including a Ninja dry run, followed by the product-copy driver. Both edit traces show the same discovery probes, then explicit configure and native build in the exported-tree driver before the product copy. These traces identify work that remains on current main; timings from the separate [phase attribution](../2026-11-29-cmake-phase-attribution/README.md) are not assigned to these traced invocations. No adapter behavior changed in this round.
