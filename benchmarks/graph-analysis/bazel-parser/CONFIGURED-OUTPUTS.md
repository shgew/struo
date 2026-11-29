# Combined Bazel action analysis and output selection

This unpublished release comparison measures one fresh Bazel `aquery` for both the action graph and selected outputs. The bridge reports the default, hidden and validation outputs from the same analysis. Starlark still selects the action closure and uses a fresh `cquery` when the projection is ambiguous or too large. Older bridges and test suites keep the original parallel queries. This change does not cache native analysis.

Both Struo binaries use main at `749a57a0bb51ea9253ff3ba8adba9235dfbe4046`, which includes the Linux host-command wait change `7cdfaf96`. The host was a Tuist macOS 26.6.2 arm64 guest with eight vCPUs and 8 GiB of memory. Build command: `CARGO_BUILD_JOBS=4 mise exec rust@1.99.0 -- cargo build --locked --release -p struo-cli --bin struo`. The synthetic fixture uses pinned [Bazel 9.3.3](https://github.com/bazelbuild/bazel/commit/b592da4fc035ac04d163aa8700b594793edadba5), a local module override, explicit host and target platforms, and one copy action. Native Bazel retains its normal warm server. Each arm retains its own workspace and local state. Each timed edit changes the produced bytes; the last edit reverts to the seed.

| Warm scenario | Native median / exploratory p95 | Struo baseline | Combined analysis |
| --- | ---: | ---: | ---: |
| No-op, 20 rounds | 0.048 / 0.096 s | 1.611 / 1.874 s | 1.420 / 1.757 s |
| Edit, 20 rounds | 0.055 / 0.068 s | 1.603 / 1.971 s | 1.487 / 1.764 s |

All 123 builds, including the seeds, returned success and produced the expected bytes. Combined analysis reduced the medians by 11.8% and 7.3% and lost one pair in each scenario. Native was faster in every pair. This host does not measure the effect of the Linux-only wait change. One earlier corrected-candidate trace spent 673 ms in workspace `query`, 824 ms in `aquery` and 29 ms in the owned copy action; those are diagnostic spans, not aggregate statistics.

The first candidate lost all 40 pairs on the same guest at source revision `1acf1903`: no-op baseline 1.598/1.634 s versus candidate 2.176/2.209 s; edit 1.595/1.711 s versus 2.264/2.519 s. The first guard counted Skyframe forwarding keys as separate configured targets and unnecessarily ran `cquery` after `aquery`. The corrected guard examines the configured targets behind those keys. A real self-dependency under an exec transition still takes the fallback.

[Raw evidence](configured-outputs-evidence.tar.gz) includes both runs, rotated execution order, commands and binary hashes, successful and losing samples, phase traces, and the executed harness. To reproduce, set `BENCH_ROOT`, `BENCH_BAZEL`, `BENCH_INSTALL`, `BENCH_STRUO`, `BENCH_BRIDGE`, `BENCH_DRIVER` and `BENCH_PYTHON` to absolute paths on a confined host. Use a baseline release binary and bridge for those variables, then run `python3 bzlmod_pair.py results 20 CANDIDATE_BINARY CANDIDATE_BRIDGE CANDIDATE_DRIVER`.
