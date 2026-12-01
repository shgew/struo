# CMake adapter warm builds

This is a Linux, local-cache comparison against native CMake/Ninja on [zlib 1.3.1](https://github.com/madler/zlib/tree/51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf). It is not a remote-cache, macOS, or cold-build benchmark.

## Reproduce

Build both Struo revisions with the same Cargo profile and keep the resulting executables. Use a quiet machine with Python 3.11+, Git, CMake, Ninja and a C compiler. Install `strace` for the optional `--trace` argument. From the repository root:

```sh
mise exec -- python3 benchmarks/cmake-adapter/run.py /path/to/before /path/to/after \
  --before-revision BASE_COMMIT --after-revision CANDIDATE_COMMIT \
  --output /tmp/cmake-consumer.json --trace /tmp/cmake-traces
```

`--layout direct` instead stages the library from the exported tree's own target. The default uses a second Struo target to consume the exported tree. Native CMake builds the same shared library, but does not copy it to an additional product directory or validate Struo's declared inputs.

Each mode has an independent live checkout, retained build tree, and home. The harness renames the checked-in `zconf.h` up front, as zlib's out-of-tree CMake configure otherwise does itself. The authored layouts build the Debug `zlib` target with examples disabled, at most two native jobs, and no Struo prefix mapping. The discovered layout builds Debug `zlib` and `zlibstatic` with examples disabled and Ninja's default job count; Struo uses compiler prefix mapping and stages the shared product. Matching targets does not make the two tools do identical work. The cache is local and the Struo change tracker is disabled. Initial builds are not included in the warm statistics; the native initial configure is outside even its seed timer. Order rotates through all six permutations across 24 rounds per scenario. No-op builds change nothing. Warm edits replace the return value of `zlibVersion` in `zutil.c` with a distinct string, using identical bytes across modes. A fresh Python process loads the shared library and checks that string after every build, outside the timer. `--trace` runs separate, untimed builds after the matrix.

Use `--layout discovered --examples` to also build the four zlib example executables in each lane. This exercises CTest's executable discovery path; the timed command still builds rather than runs the tests.

The p95 is the exploratory nearest-rank statistic. Keep all samples, including outliers and cases where native wins. Neither differences between medians nor traced wall times establish a general speedup.

## Results, November 29, 2026

Median / exploratory p95 in milliseconds, 24 observations per cell. Both Struo executables are unoptimized local builds. Tool versions and binary SHA-256 values are in the raw evidence.

| Layout | Scenario | Before | After | Native | Pairs faster than before |
| --- | --- | ---: | ---: | ---: | ---: |
| Consumer | No-op | 244.9 / 260.1 | 236.0 / 252.0 | 3.7 / 4.7 | 20 / 24 |
| Consumer | Warm edit | 297.4 / 323.4 | 286.1 / 300.8 | 32.4 / 37.3 | 21 / 24 |
| Direct | No-op | 226.9 / 235.5 | 222.9 / 237.5 | 3.7 / 4.2 | 16 / 24 |
| Direct | Warm edit | 286.4 / 305.4 | 277.7 / 288.9 | 32.9 / 36.2 | 23 / 24 |

The consumer median fell 3.6% on no-ops and 3.8% on warm edits. The direct median fell 1.8% and 3.1%, respectively; direct no-op p95 increased by 2.0 ms. **Neither layout reaches native parity.** Comparing debug Struo against native identifies a gap for these executables, not the size of the release-mode gap.

- [Consumer samples](results/consumer.json) and [direct samples](results/direct.json) retain all 288 timed builds, 6 initial builds, output logs, observed library values and edit hashes. A separate validation recomputed each median and p95, checked the 24 balanced triples in each scenario, and checked every observed value.
- The [initial baseline control](results/initial-profile.json) used the same executable on both Struo sides for six direct-layout rounds, with its diagnostic trace runs before the matrix. It is not pooled with the 24-round measurements.
- The [initial](results/profile-traces.tar.gz), [consumer](results/consumer-traces.tar.gz) and [direct](results/direct-traces.tar.gz) archives retain the unfiltered process and filesystem traces from separate builds. Each before/after trace pair loses one `cmake -E copy` process and retains the Ninja dry run. The matching version-probe counts in the consumer traces do not establish a subprocess-count benefit from moving copy-only analysis below its early return.
- The new executable-staging regression failed on the baseline because it resolved the copy-only target's nonexistent build program; the candidate passed all 45 CMake ShellSpec examples. The review follow-up found no new adapter blocker. It identified a separate, pre-existing race if an undeclared `file(READ)` input changes between configure reading it and the post-build walk; this optimization does not address that race.

## Optimized follow-up: idle stamp writes

Both Struo binaries use `cargo build --release` with LTO disabled and 16 codegen units. The candidate stops rewriting private stamps on no-op builds and rejects compiler replacement during validation instead of recording the replacement as if it built the existing outputs. It leaves both compiler identity checks in place. Median / exploratory p95 in milliseconds, 24 observations per cell:

| Layout | Scenario | Before | After | Native |
| --- | --- | ---: | ---: | ---: |
| Consumer | No-op | 46.14 / 47.66 | 46.59 / 47.45 | 2.49 / 2.89 |
| Consumer | Warm edit | 84.37 / 86.51 | 85.85 / 88.47 | 25.92 / 27.71 |
| Direct | No-op | 42.71 / 43.90 | 43.39 / 44.83 | 2.43 / 2.80 |
| Direct | Warm edit | 80.90 / 81.91 | 81.78 / 83.75 | 25.56 / 26.93 |

No median improvement was observed; native still wins all four comparisons. The [consumer](results/optimized/consumer.json) and [direct](results/optimized/direct.json) JSON records retain 288 checked timed builds and six seeds, independently verified against the recorded medians and p95s. Both layouts also have [consumer traces](results/optimized/consumer-traces.tar.gz) or [direct traces](results/optimized/direct-traces.tar.gz) from separate runs. The optimized no-op still executes the tool version probes, CMake driver, and Ninja dry run. Trace intervals are not untraced phase timings.

Both new ShellSpec cases failed against the first-round binary. The optimized candidate passed 47/47 CMake examples, including unchanged stamp and exported marker checks and a deterministic compiler replacement during Ninja's dry run followed by a successful retry. This follow-up is a correctness fix, not a speedup.

## Reference implementations

- [CMake's Ninja build command](https://github.com/Kitware/CMake/blob/f3a3cb0c6542ee497d8e9ec85f3603acb64736ca/Source/cmGlobalNinjaGenerator.cxx#L1017) delegates native execution to Ninja. [Ninja's dirty scan](https://github.com/ninja-build/ninja/blob/3441b633c2fe2c494e958780ba0f4227b1327634/src/graph.cc#L49) follows graph edges, dependency records, and file status. It cannot replace the adapter's checks for files the configure or build steps read without telling Ninja.
- [Bazel rules_foreign_cc](https://github.com/bazel-contrib/rules_foreign_cc/blob/aa554e6002e686a95ef08d93f2f205c4d299c8e0/foreign_cc/cmake.bzl#L198) generates configure, build, and optional install commands from the selected C/C++ toolchain and declared settings. Its rule delegates the foreign build as a unit; it does not implement Ninja's dirty scan in its own language.
