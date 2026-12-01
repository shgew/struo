# Rejected CMake discovery placeholder reuse

On optimized Linux release `e94dabd33d65cc697541d7206dc9bc8b460656d1`, the [candidate](rejected.patch.gz) skipped `cmake -E make_directory` and `touch` when the executable placeholders for CTest discovery already existed. [CTest 4.5.0](https://github.com/Kitware/CMake/blob/v4.5.0/Source/CTest/cmCTestTestHandler.cxx) looks for an existing executable path when listing tests. The candidate still ran CTest and kept the resolver lock, configure fingerprint and Ninja checks. The restoration spec failed on the baseline, and all 49 CMake ShellSpec examples passed with the candidate.

Both matrices used the [pinned zlib harness](../../README.md), with 24 rounds per scenario and cell. `--layout discovered --examples` enables the four zlib executables in all lanes. The default discovered layout disables them and is the negative control. All 300 samples, including seed and revert controls, are retained. Median / exploratory nearest-rank p95:

| Layout | Scenario | Baseline | Candidate | Native |
| --- | --- | ---: | ---: | ---: |
| [Examples enabled](examples.json) | No-op | 72.04 / 74.34 ms | 67.68 / 70.27 ms | 2.65 / 3.09 ms |
| | Warm edit | 118.15 / 126.54 ms | 116.59 / 120.86 ms | 35.40 / 36.36 ms |
| [Examples disabled](control.json) | No-op | 64.46 / 66.82 ms | 63.22 / 64.46 ms | 2.46 / 2.92 ms |
| | Warm edit | 111.36 / 118.19 ms | 110.16 / 116.88 ms | 32.66 / 34.27 ms |

Adversarial review found that the filter records a missing file before creating it. A fresh graph can therefore invalidate its own recorded observation, and a cached repair record can match the missing state if the placeholder is removed again. The package lock serializes fresh resolvers but does not serialize observation replay. This candidate was discarded rather than weakening replay checks or adding a shared runtime API for this result. The examples-disabled control also moved, so the full median difference in the examples-enabled run cannot be attributed to placeholder reuse. Native parity remains unmet.
