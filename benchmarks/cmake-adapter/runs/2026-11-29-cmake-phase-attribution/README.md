# CMake release no-op and warm-edit attribution

Optimized Linux release `00c5acba1499ea25c05d239463a8700c8c93f96e` on pinned discovered zlib 1.3.1. The [paired control](discovered-aa.json) uses identical Struo binaries in two isolated lanes against native CMake/Ninja. Each cell has 24 samples. Median / exploratory nearest-rank p95:

| Scenario | Struo A | Struo B | Native |
| --- | ---: | ---: | ---: |
| No-op | 64.16 / 66.32 ms | 63.35 / 66.03 ms | 2.45 / 3.01 ms |
| Warm edit | 108.66 / 109.76 ms | 108.74 / 111.48 ms | 33.07 / 33.65 ms |

Separate [session-log samples](phase-pairs.json) alternated nine no-ops and nine semantic edits and checked the built `zlibVersion()` each time. No-op median wall was 64.67 ms: 5.34 ms from invocation configuration to schema cache hit, 26.96 ms to Starlark target analysis, and 28.46 ms from analysis to finish, including 13 ms in the exported-tree action and 4 ms in the copy action. Warm-edit median wall was 112.43 ms: 5.37 ms, 27.09 ms, and 75.95 ms respectively, including 58 ms in the exported-tree action and 4 ms in the copy action. Action intervals are nested, and medians need not add up.

Four separate [warm-edit process traces](edit-process-spans.json) put median explicit configure at 10.85 ms and `cmake --build` at 34.62 ms. The latter is close to native's entire warm edit; it is not all adapter overhead.

Skipping explicit configure on a dirty native build is not safe. [CMake's Ninja regeneration edge](https://github.com/Kitware/CMake/blob/v4.5.0/Source/cmGlobalNinjaGenerator.cxx) lists tracked configure inputs and optionally verifies configured globs. [Ninja's dirty scan](https://github.com/ninja-build/ninja/blob/v1.13.2/src/graph.cc) follows those edges, not arbitrary reads during configure. In a local CMake 4.5.0 fixture, `file(READ)` selected the value 11 compiled into a probe. After changing that file to 29 and editing the C source, `cmake --build` recompiled the probe but it still printed 11. Explicit reconfigure and build then produced 29. The existing Struo shared-tree configure-read ShellSpec covers this freshness contract. No runtime change was made.
