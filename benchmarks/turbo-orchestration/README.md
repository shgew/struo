# Turbo output snapshot orchestration

This experiment compares the Struo adapter before and after coalescing output scans and copying each identical whole-tree root only once. The native control uses Turborepo 2.11.13 directly. The benchmark pins the fixture by Git tree, verifies Node 26.10.0, pnpm 10.19.0 and the installed Turbo version, and checks that the Struo executable digests stay constant through the run.

Run with the pinned Node and pnpm already on `PATH`, and keep both executables unchanged until timing is complete:

```sh
python3 benchmarks/turbo-orchestration/run.py /path/to/baseline/struo /path/to/candidate/struo /path/to/results
```

`fixture` is the seven-package acceptance workspace with checkout-local install and generated paths ignored. `overlap` adds 256 generated chunks and overlapping positive output globs. Each tool gets its own Git checkout, home, install, cache and retained outputs. Each scenario has 20 no-ops and 20 edits per tool, rotating the order. Each no-op reuses the last build, and each edit changes the core greeting read by the web build. The script checks the expected hit or miss, final HTML and every generated chunk outside the timer. Setup and seed builds are retained but excluded. The p95 is nearest-rank and exploratory. These are local-cache measurements, not a remote benchmark.

## Results

Linux x86-64 orb, 16 visible CPUs, Rust 1.99.0, debug Struo binaries with debug info disabled, tracker enabled. Struo baseline: `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`. The timed candidate differs only by the adapter patch itself; see `results/candidate.patch.gz`. All 240 timed builds and six seeds passed output and cache checks, and the harness verified unchanged executable checksums.

| Scenario | Before median / p95 | After median / p95 | Native median / p95 |
| --- | ---: | ---: | ---: |
| Fixture no-op | 191 / 198 ms | 184 / 189 ms | 33 / 45 ms |
| Fixture warm edit | 260 / 267 ms | 253 / 262 ms | 328 / 351 ms |
| Overlap no-op | 197 / 211 ms | 190 / 205 ms | 37 / 52 ms |
| Overlap warm edit | 293 / 304 ms | 266 / 285 ms | 337 / 354 ms |

Warm-edit median improved 9.3% on the overlap fixture and 2.6% on the original fixture. After lost to before in four of 80 pairs and to native in all 40 no-op pairs. It beat native on all 40 warm edits. The small no-op differences between Struo variants are not attributed to capture, which is not on the no-op path. The native no-op lead remains. These results do not establish release-build parity.

`results/raw.tar.gz` retains timings, stdout/stderr, Struo sessions, the initial tracker-off process traces, and regression logs. An earlier tracker-off benchmark trial ran concurrently with an executable rebuild and failed a no-op cache assertion; it is not used in the table. Another diagnostic used the preceding revision of scan pruning and is likewise not pooled. A broader nested-tree replay rewrite was abandoned after review found changes to symlink and directory behavior. This round retains the existing replay and negation implementation, including the pre-existing child-first overlap limitation.

## Reference implementations

- [Turborepo task hash](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-task-hash/src/lib.rs#L620-L706) combines package files, global and dependency hashes, external dependency identity, outputs, and environment. Struo does not replace its own source validation with that hash.
- [Turborepo task output caching](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-run-cache/src/lib.rs#L796-L847) walks output inclusions and exclusions and deduplicates selected paths. [Native local cache publication](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-cache/src/fs.rs#L312-L332) writes one archive and publishes it atomically. [Native restore](https://github.com/vercel/turborepo/blob/c5ec6b7daecd18283bd3a931ff297f4dafcf3b71/crates/turborepo-run-cache/src/lib.rs#L622-L678) can skip restoring unchanged outputs when an output watcher is connected.
- [Bazel rules_js](https://github.com/aspect-build/rules_js/blob/f5f3e319f89b29ebd7bf542d607efe77316cc515/js/private/js_run_binary.bzl#L294-L322) assembles declared transitive JS inputs and optional staging. It [declares the binary's files and output directories](https://github.com/aspect-build/rules_js/blob/f5f3e319f89b29ebd7bf542d607efe77316cc515/js/private/js_run_binary.bzl#L423-L441) instead of rerunning a native package-graph probe to recover them. This comparison supports retaining explicit inputs and outputs, not assuming arbitrary Turbo graphs can be inferred from the lockfile alone.
