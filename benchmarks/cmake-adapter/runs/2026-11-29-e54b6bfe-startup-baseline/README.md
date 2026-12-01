# Discovered CMake startup baseline after shared changes

This compares released source revisions `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` and `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d`, not the experimental CMake patch. Both local Linux binaries were built with `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli -j 5`. The [adapter harness](../../README.md) used `--layout discovered` on pinned zlib 1.3.1. Native and Struo build the same two library targets; Struo also discovers the graph and stages the shared library. The semantic check loads that shared library, not the static archive.

Median / exploratory nearest-rank p95 in milliseconds, 24 observations per cell:

| Scenario | Earlier Struo | Newer Struo | Native CMake/Ninja |
| --- | ---: | ---: | ---: |
| No-op | 372.68 / 377.85 | 328.37 / 341.62 | 2.60 / 3.18 |
| Warm edit | 419.32 / 435.63 | 375.03 / 389.09 | 32.83 / 35.02 |

The newer revision improves both medians by about 44 ms but does not reach native parity. The CMake adapter is identical at both revisions, so this comparison does not isolate an adapter improvement or attribute the result to a particular shared commit. The [raw samples](discovered.json) contain revisions, tool versions, binary checksums, edit hashes and all output controls; the separate [syscall traces](discovered-traces.tar.gz) are not included in the timing table.

## No-op phase profile on the newer binary

Twelve additional no-ops on the same release binary at `e54b6bfe`, using one retained discovered zlib tree and the same tools, tracker setting and library check. `python3` measured command wall time, and the phase intervals come from the ordinary Struo session logs. They are separate from the paired matrix above.

| Interval | Median | Range |
| --- | ---: | ---: |
| Command wall time | 325.85 ms | 322.06 to 333.66 ms |
| Invocation configuration to schema-cache hit | 13.28 ms | 13.02 to 14.02 ms |
| Schema-cache hit to target analysis | 253.47 ms | 249.09 to 260.59 ms |
| Invocation configuration to target analysis | 266.73 ms | 262.34 to 273.84 ms |
| Target analysis to session finish | 51.63 ms | 51.21 to 54.19 ms |

Five separate process-only traces used `strace --seccomp-bpf -f -ttt -e trace=execve,exit_group`. The median interval from Struo's exec to the first Ninja `-t targets` exec was 193.60 ms (188.82 to 198.79 ms). A separate fd-decoded trace found 964 successful, nonempty `getdents64` calls across 41 paths before that first query. The fixture root and ordinary child directories were enumerated 26 times each. A separate syscall-stack trace attributed 1,107 pre-query directory-read calls to a stack with a native-project frame and 812 more to a `WalkDir` frame without a resolved native-project caller. These counts include EOF reads in the stack trace but not the fd-decoded trace. Instrumented intervals are diagnostic, not comparable to untraced phase timings.

The largest open lead is repeated native membership collection or validation. A cache-hit marker rules out a cold schema load as the explanation for the whole interval. The traces do not measure CPU time per caller or establish which validation calls can safely share evidence. Reuse must still notice new or removed markers, changes to workspace exclusions, and resolver inputs. Ninja's [dirty scan](https://github.com/ninja-build/ninja/blob/v1.13.2/src/graph.cc) follows the loaded build graph; CMake's [Ninja driver](https://github.com/Kitware/CMake/blob/v4.5.0/Source/cmGlobalNinjaGenerator.cxx) delegates the generated build to Ninja. [Bazel rules_foreign_cc](https://github.com/bazel-contrib/rules_foreign_cc/blob/aa554e6002e686a95ef08d93f2f205c4d299c8e/foreign_cc/cmake.bzl) declares the foreign build as an action and delegates configure and build. None of these paths substitutes for checking membership of Struo's workspace graph.

[Phase samples](phase-samples.json) and [raw diagnostic traces and session logs](phase-traces.tar.gz) are retained separately from the timing matrix.

## Caller attribution on `3765d90c`

A temporary caller-timing patch on release `3765d90cb5741839863014f0fc5e6d39813f2735` measured six no-ops on the same retained fixture. Each native scan processed 23 schemas and visited 291 entries. Median times in milliseconds:

| Caller | Native scan | Entire validation |
| --- | ---: | ---: |
| Invocation configuration | None | 0.013 |
| Initial seed discovery | 0.825 | Not a validation |
| Workspace target load | 0.694 | 0.947 |
| Analysis engine loading | 0.708 | 0.971 |
| Graph load | 0.684 | 0.910 |
| Before resolver expansion | 0.685 | 0.894 |
| After resolver expansion | 0.769 | 1.201 |

The six scan medians sum to 4.37 ms. Even all five full validations plus seed discovery total only about 5.75 ms on this fixture. That rules them out as the main explanation for the roughly 267 ms before target analysis on the earlier profile. The kernel directory-read counts alone overstated how much time a change here could save. No freshness check was removed. [Instrumentation and raw caller timings](caller-profile.tar.gz) are available for reproduction; the temporary patch is not a production change.

## Release loader phase attribution on `3765d90c`

The same fixture ran eight times under a separate release binary with temporary timers around the loader and resolver. The first invocation after rebuilding is retained in the raw evidence but excluded from the table: it took 208.11 ms to load workspace targets and 360.83 ms in resolver expansion. All eight returned `completed` and the same action digest. The change tracker was disabled, so the derived graph was loaded afresh each time.

| Phase | Median | Range (7 warm runs) |
| --- | ---: | ---: |
| Workspace target load and local-state lookup | 16.23 ms | 16.01 to 16.44 ms |
| Analysis engine setup | 6.05 ms | 5.83 to 6.39 ms |
| Derived graph cache lookup (miss) | 0.07 ms | 0.07 to 0.08 ms |
| Graph load | 248.96 ms | 243.92 to 252.84 ms |
| ↳ Resolver source composition | 0.02 ms | 0.02 to 0.03 ms |
| ↳ Full resolver prelude parse | 46.96 ms | 46.21 to 47.26 ms |
| ↳ Resolver globals, evaluation and export collection | 112.70 ms | 111.65 to 115.33 ms |
| ↳ Resolver callbacks and expansion | 53.37 ms | 52.38 to 58.29 ms |
| ↳ Other graph loading work (per-run residual) | 33.40 ms | 33.22 to 34.28 ms |
| Tool resolution and admission | 0.18 ms | 0.17 to 0.18 ms |
| Session setup | 0.22 ms | 0.21 to 0.23 ms |

Subtracting the separately measured 43 ms for the built-in export index from the earlier 253.47 ms leaves about 210 ms as a working estimate, not an isolated measurement. The 112.70 ms resolver interval includes evaluating the complete combined prelude and scanning the resulting module for resolver exports, not a direct call to the separate built-in source-selection index. A paired run with the index change is needed to establish any overlap. [The timing patch, raw measurements, and build records](loader-profile.tar.gz) are retained here. The patch was removed after profiling.
