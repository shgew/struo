# Checkout-independent memo reuse improves fresh consumers, mbx still wins

The unpublished Struo candidate reduces fresh-consumer unpack-plus-build medians by 81.55% unchanged, 60.79% leaf and 59.01% core against its pinned main baseline. It loses all 15 paired observations against mbx 2.0.0. A separate same-binary ablation attributes a 27.16% unchanged total-time reduction to memo reuse, n=3 per mode.

## Scope and implementation

Analysis memos now live in the configured cache's local directory, outside the checkout. Recreating a checkout at the same canonical path can reuse those records. Executable identity hashes content, with a settled-metadata shortcut and a process-local identity cache, so identical reinstalls remain compatible. Observation, schema, action-set and transitive-set compatibility checks still apply.

Canonical workspace paths remain part of the keys. Moving a checkout deliberately misses. Analysis records can contain observed environment values, so Struo does not upload them to remote providers. Treat a local cache archive as private build state. This implementation does not provide cross-root or remote memo portability.

The candidate also includes the previously validated directory-reuse and Cargo metadata-frontier changes, unchanged. The main comparison measures all three together. The separate memo ablation holds that candidate and its seed fixed to isolate enabling analysis memoization.

## Pinned inputs

- Struo base: [51efc171](https://github.com/tuist/struo/commit/51efc171e155643d295aac464cefb42c3205068c), normal release builds, uncommitted candidate.
- Fetched origin/main after measurement: [8f432e0e](https://github.com/tuist/struo/commit/8f432e0e6972fc4f49a43f199a71557344511913). Its diff from the tested base contains only three GitHub workflow files. Pending incremental graph-application changes from another thread are excluded.
- Candidate binary SHA-256: `3e20bd934da509a4620f438b67bad9ef40058b9505651c832d180cd9dbd28dc2`.
- Main binary SHA-256: `5dba04023a76d0012b57bcb23a7a9ac81987129b04e7eae7658b44fad82e96eb`.
- mbx 2.0.0 binary SHA-256: `9c51e168a9896aaa52b1ffb19f7151ba9c1e8527b2cba45c5040db1aa1c06ae2`.
- Complete candidate patch SHA-256: `21c5abe3d80bb731348ef66327211e47225adde3ea2a707e62c5619c5e67d881`.
- Helix upstream: [1a3fdfda](https://github.com/helix-editor/helix/commit/1a3fdfda6dfdda4567af6093a6249bb2bb422fc6); prepared base: `d19f4436ed7feaf1604cbf657269df3ec444ff1f`. The retained bundle and patches contain the exact base, leaf/core comment commits and semantic change/revert.
- Linux x86-64, AMD EPYC, Rust/Cargo 1.100.1. See current `meta.json` for host, process limits and exact toolchain. `inputs/meta.json` and `inputs/run.py` are prior-run provenance, not current metadata.

Release build: `CARGO_TARGET_DIR=/dev/shm/struo-memo-target mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 2`.

Each observation clones a fresh checkout at one fixed path, with no prior outputs or checkout analysis. The harness restores the tool's independent zstd-3 cache archive from tmpfs to root disk and times unpacking separately. It retains native incremental defaults, uses equivalent dev/debug=0 settings, disables grammar downloads for all tools, and uses the same prefetched offline Cargo dependencies. Struo uses the local cache provider and no managed local execution-state option. No compilation, rendering or profiling competes with measured builds; OS caches remain unflushed.

Unlike the previous experiment's raw `cp -a` restoration, this experiment unpacks compressed archives for every tool. Cross-experiment total times are not comparable. This is fresh-consumer local-cache restoration, not warm-local editing, a cold-clean comparison or a cloud/network benchmark. mbx's archive includes managed Cargo target/compiler state; Struo restores its own CAS/action/analysis records. Equal archive byte counts are not a goal.

## Five alternating rounds

Seconds, median [minimum, maximum], n=5 per cell. Total is each observation's unpack plus build; it is not the sum of independent medians.

| Fresh consumer | Main build | Candidate build | mbx build |
| --- | ---: | ---: | ---: |
| Unchanged | 30.976 [28.058, 35.872] | 5.456 [5.054, 5.583] | 0.808 [0.507, 0.906] |
| Leaf-comment commit | 43.245 [40.746, 44.324] | 16.772 [15.667, 17.786] | 3.936 [3.862, 5.184] |
| Core-comment commit | 41.548 [39.238, 44.046] | 16.874 [15.349, 18.134] | 4.472 [4.094, 5.010] |

| Fresh consumer | Main unpack + build | Candidate unpack + build | mbx unpack + build |
| --- | ---: | ---: | ---: |
| Unchanged | 31.180 [28.278, 36.202] | 5.754 [5.299, 5.818] | 2.868 [1.965, 3.744] |
| Leaf-comment commit | 43.434 [40.944, 44.531] | 17.030 [15.883, 18.081] | 6.251 [5.334, 7.643] |
| Core-comment commit | 41.771 [39.458, 44.241] | 17.122 [15.546, 18.426] | 6.367 [6.021, 7.321] |

Unpack medians for unchanged/leaf/core are main 0.204/0.201/0.215 s, candidate 0.245/0.258/0.234 s and mbx 2.059/2.311/2.103 s. Candidate/main median paired total ratios are 0.184541/0.410024/0.393989. The candidate wins all 15 main-baseline pairs and loses all 15 mbx pairs. Candidate/mbx ratios of total medians are 2.006/2.724/2.689. These samples do not establish build p95, native parity or equivalence.

All five unchanged Struo observations hit 845/845 actions. Main logs 281 expansions and 4,820 materializations of 548 unique paths; the candidate logs zero evaluations of expansions and 548 materializations of 548 unique paths. Leaf/core candidate observations have 16 non-hit actions each, not the smaller command counts from earlier warm-local experiments.

mbx reports zero compilations started from fetched incremental state in the changed-commit observations. Unchanged runs report 20 object hits and zero misses. This run does not demonstrate its shared-incremental headline feature. No cache-policy override or disk-pressure eviction occurs. Minimum observed mbx after-build free space is 6,417,727,488 bytes, above its default 5-GiB threshold.

Empty-output Cargo at the unchanged base takes 18.475 s median [16.135, 20.543], n=5. That is a separate no-build-cache population, not an edit baseline or proof of pre-cache parity. No peak-RSS or process-tree memory measurement occurred.

## Memo-only ablation

Three alternating memo-enabled/disabled pairs use the same candidate binary and the same restored seed. They are separate from the main five-round population.

| Mode | Build median | Unpack + build median | Expansions evaluated per observation |
| --- | ---: | ---: | ---: |
| Memo enabled | 5.846 s | 6.105 s | 0 |
| Memo disabled | 8.149 s | 8.381 s | 21 |

Memo-enabled observations win all three pairs. Reduction of medians is 28.26% build-only and 27.16% including unpack. All six builds hit 845/845 actions and pass artifact, commit, help and semantic checks. This measures the memo feature on this candidate, not the time of any one internal function.

## Acquisition and prime costs

Dependencies, toolchains and mbx acquisition before seeding are prepared and unmeasured. The following empty-tool-cache seed builds and archive creation costs are excluded from consumer timings, n=1 per tool:

| Tool | Seed build | Archive creation | Logical snapshot bytes | zstd-3 archive bytes |
| --- | ---: | ---: | ---: | ---: |
| Main | 70.681 s | 0.356 s | 285,123,518 | 284,551,345 |
| Candidate | 27.168 s | 0.286 s | 331,726,989 | 286,398,797 |
| mbx | 22.060 s | 1.832 s | 1,914,517,781 | 674,165,455 |

The candidate's analysis records increase the logical cache size. A smaller cache than mbx does not establish lower memory consumption. No cache upload/download cost is measured.

## Correctness and retained failures

`python3 verify.py` passes 61 primary builds, 50 main observations, commit/help and semantic change/revert controls, action/replay counters and mbx disk policy. `python3 analyze.py` also checks the six ablation builds and 16 separate compatibility controls. Help outputs match byte-for-byte within each source commit, rather than across commits whose version lines differ.

Compatibility controls compare Struo with clean Cargo for an identical reinstall, dependency behavior change, compiler debug-assertion option, removed source, relocation, corrupt records and unavailable memo storage. Reinstall reuses two memoized expansions. Dependency/option changes produce the changed expected output. Removed source fails as expected. Relocation reuses no memos; corrupt/unavailable records fall back and produce the expected artifact. No whole-editor or compiler-equivalence test is claimed.

New-code validation passes 292 graph-analysis unit tests (seven ignored), 57 deferred-graph integration tests, 16 Cargo registry prelude tests and 34 ShellSpec examples. Strict release CLI Clippy and workspace formatting pass. No full-workspace test run or Tuist history comparison is claimed; this checkout has no root Tuist project configuration.

Retained failed attempts include the initial Rust visibility compilation, an obsolete ShellSpec location assertion, a control harness selecting multiple binary artifacts after test builds, and a control harness searching DEBUG logs for TRACE messages. The final summarizer initially compared help output across different commits and failed after the primary verifier passed. Its original code and the five expected per-commit checksums remain in `attempts/summary-help-comparison`. Correcting grouping required no rerun or removal of timing observations.

The first post-run extraction of preserved mise files applied the current umask and caused a mode comparison failure. Re-extraction with `--same-permissions` restores the archived modes and passes comparison. This occurs after timing and does not enter performance samples.

## Restoration, evidence and delivery

Inactive mise installations, the global Cargo source registry, historical diagnostics, the original active cache and the original checkout's analysis records return to their paths and pass archive comparisons. Backups and disposable benchmark checkout/cache/seed states are removed. The original dirty tree's tracked patch and the prior isolated candidate's tracked patch match their saved SHA-256 values. The two active-cache aliases still share their original device/inode. See `restoration.json` and restoration logs.

The candidate remains in `/home/user/struo-memo-source`, detached at the tested base, with uncommitted and unpushed changes. The original experimental source is untouched. No commit, push, merge, animation or Codex/Bazel comparison occurred.

Current metadata, exact source patch, fixture bundle, controls, samples, logs and failed-attempt evidence accompany this report. `summary.json` comes from `verify.py`; `comparison-summary.json` and `ratios.json` come from `analyze.py`; the separate ablation summary remains in its own directory. Regenerate and verify offline with `sha256sum -c SHA256SUMS`, `python3 verify.py`, and `python3 analyze.py`. `execute.sh` records the executed timing driver; it refuses existing sample directories. Reproduction requires the pinned binaries, prepared dependency store, fixture and sufficient disk headroom described in `run.py` and `meta.json`.
