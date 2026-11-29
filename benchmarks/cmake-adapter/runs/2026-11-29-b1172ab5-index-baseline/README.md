# CMake loader after the built-in export index

This profiles the optimized Linux binary at `b1172ab5d5a3831b70dc4b2ce00c954eff3f9746` with only the [timing probes](loader-profile.tar.gz) applied. The selective resolver candidate was set aside. The same retained discovered zlib 1.3.1 workspace was built eight times with `STRUO_CHANGE_TRACKER=0`. Each built shared library returned `1.3.1`, and all invocations reported the same action digest. The first invocation after rebuilding is retained in the archive but excluded from the warm table.

| Median phase (ms) | Earlier `3765d90c` | Index-only `b1172ab5` |
| --- | ---: | ---: |
| Loader total | 272.01 | 269.22 |
| Workspace target load and local-state lookup | 16.23 | 16.32 |
| Analysis engine setup | 6.05 | 6.02 |
| Derived graph cache lookup (miss) | 0.07 | 0.08 |
| Graph load | 248.96 | 246.41 |
| ↳ Resolver source composition | 0.02 | 0.02 |
| ↳ Full resolver prelude parse | 46.96 | 47.28 |
| ↳ Resolver globals, evaluation and export collection | 112.70 | 112.50 |
| ↳ Resolver callbacks and expansion | 53.37 | 52.87 |
| ↳ Other graph loading (per-run residual) | 33.40 | 33.67 |
| Tool resolution and admission | 0.18 | 0.18 |
| Session setup | 0.22 | 0.22 |

The full resolver parse and evaluation still cost about 160 ms on discovered zlib after the export index landed. These revisions bracket other shared changes, so the diagnostic comparison does not isolate the index’s effect on overall wall time. It does show that the larger resolver phase remains on the new baseline. The seven warm wall times were 329–336 ms. The release profile used `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli` at both revisions.

## Paired release comparison on the same head

Both uninstrumented Struo binaries use `b1172ab5` and its export index; only the candidate adds [selective resolver loading](candidate.patch.gz). The [adapter harness](../../README.md) pinned discovered zlib at `51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf`, disabled the change tracker, and verified the built shared library version after each timed invocation and for the seed and revert controls.

| Median / exploratory p95 (ms), 24 per cell | Index only | Index + selection | Native CMake/Ninja |
| --- | ---: | ---: | ---: |
| No-op | 331.42 / 341.43 | 129.21 / 132.54 | 2.58 / 3.02 |
| Warm edit | 391.98 / 400.36 | 181.41 / 185.99 | 34.13 / 35.32 |

Selection saves 202.21 ms (61%) on the no-op median and 210.57 ms (54%) on the warm edit. Native remains about 50× and 5.3× faster, respectively. This is not a cross-ecosystem or tracker-enabled result. [Raw samples and binary hashes](discovered.json) and [separate syscall traces](discovered-traces.tar.gz) are retained.
