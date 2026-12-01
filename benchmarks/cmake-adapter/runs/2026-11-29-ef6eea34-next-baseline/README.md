# Shipped CMake baseline and run-to-run control

Both Struo lanes are the same optimized Linux binary from `ef6eea34dca3f8ad345fbf610c9e6516de5a87ea`. This [paired discovered-zlib run](../../README.md) compares two independent warm worktrees running the same binary against native CMake/Ninja, so differences between the Struo lanes are not speedups. Each cell has 24 samples; p95 is exploratory and uses nearest rank. All 150 samples, including version checks after the timed builds and revert controls, are in [discovered-aa.json](discovered-aa.json).

| Scenario | Struo A median / p95 | Struo B median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 77.28 / 79.77 ms | 75.98 / 78.59 ms | 2.74 / 3.24 ms |
| Warm edit | 127.51 / 140.81 ms | 127.01 / 143.38 ms | 35.18 / 45.70 ms |

Struo is still about 28× slower for no-ops and 3.6× slower for warm edits. The Struo lanes differ by 1.30 ms on the no-op median and 0.50 ms on the warm-edit median despite identical code. ShellSpec on the same binary passed 48 CMake examples.

## Follow-up on `d9fadb99` (not adopted)

Four warm process traces of the rebased release on the retained fixture showed the first Ninja discovery query at 33.2–34.6 ms and the exported-tree driver at 65.4–87.2 ms from Struo process start. A first replay reconfigured and is excluded from these warm ranges. These are trace offsets, not whole-build benchmark times.

[CMake 4.5.0 globbing](https://github.com/Kitware/CMake/blob/v4.5.0/Source/kwsys/Glob.cxx) already includes dotfiles in `*`, and the [file command](https://github.com/Kitware/CMake/blob/v4.5.0/Source/cmFileCommand.cxx) sorts and deduplicates its results. Unlike [Bazel's foreign CMake rule](https://github.com/bazel-contrib/rules_foreign_cc/blob/aa554e6002e686a95ef08d93f2f205c4d299c8e/foreign_cc/cmake.bzl), Struo's exported tree uses a separate freshness walk. A scratch driver removed the second top-level glob pattern and both extra sorts without removing any freshness checks. The marker bytes and all four stamp contents and mtimes matched the baseline after each invocation.

After the seed, [24 driver-only no-op pairs](glob-driver.json) alternated starting order. Median / exploratory p95 was **11.996 / 12.519 ms** before and **12.060 / 12.503 ms** after, with 12 candidate losses. The optimization did not earn a runtime change or a full release matrix.

## Rebased control on `d57cb8ca`

Both Struo lanes ran the same release binary from `d57cb8ca44373f31dfdc27df31884c4eb7fdfb5e` with the same build settings and 24 rounds per scenario. The [raw matrix](discovered-d57cb8ca-aa.json) contains all 150 samples and semantic controls. This is a fresh baseline, not an isolated measurement of an upstream change.

| Scenario | Struo A median / p95 | Struo B median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 63.85 / 68.33 ms | 63.96 / 66.91 ms | 2.60 / 2.96 ms |
| Warm edit | 109.28 / 112.26 ms | 109.37 / 112.02 ms | 32.50 / 34.78 ms |
