# Hidden progress-ticker experiment

The terminal-policy fix removes hidden progress-ticker threads but does not establish an elapsed-time improvement. Struo still loses all 15 paired fresh-consumer observations against mbx. The retained CPU captures point to graph expansion application, including scheduler reconstruction and validation, rather than resource admission as the next larger target.

## Pinned inputs and reproduction

Both Struo executables pin `51efc171e155643d295aac464cefb42c3205068c` plus the recorded unpublished patches. The baseline already includes directory reuse, Cargo metadata-frontier batching and cache-local analysis memos. The candidate adds only the reporter policy normalization and an existing unit-fixture adjustment. The rejected missing-prefix and descriptor path experiments are absent. No other thread's incremental-validation or scheduler change is included.

`meta.json` records the host, toolchain, fixture branches, exact binary hashes and build command. Candidate binary SHA-256 is `9075cc1d0fe6e2719211ebb11d8e0f820cce09898614cebf176f73b84119e5d4`; complete source-patch SHA-256 is `51a6c4ac3169525750f0b8ee9dbdba3f6431115a8c6f9a5e5954de7b2622ebc5`. Main advanced during compilation to `ae3c352cb2823bf7e4f0964d8fd3913dad653504`, including a JWT dependency/lockfile update. These binaries exclude those changes and are not exact-head or published-release builds.

`execute.sh` records the executed protocol; `inputs/run.py` preserves commands and environment. Each observation starts with a fresh checkout at the same canonical path and independently unpacks its tool-cache archive from RAM to disk. Native incremental/profile defaults and prefetched offline dependencies remain unchanged. mbx restores managed Cargo target/compiler state; Struo restores CAS/action/analysis data. OS caches remain unflushed. No compilation, rendering or profiling competes with ordinary timing. This population is neither warm-local editing nor cloud-cache/cold-clean evidence.

The byte-identical baseline seed comes from the preceding descriptor experiment. Its prime cost was 25.313 s and its archive hash appears in `meta.json`. Candidate and mbx seeds are new: 26.127/18.367 s, n=1 each. Archive creation costs are 0.162/1.635 s; compressed sizes are 286,411,099/673,873,962 bytes. Those costs stay outside the consumer totals. Earlier dependency/tool acquisition remains prefetched and unmeasured. Minimum mbx after-build free space is checked against its default 5-GiB threshold; no cache-policy override or pressure eviction is used.

## Results

Median unpack-plus-build seconds, n=5 per cell:

| Fresh consumer | Memo baseline | Hidden-ticker fix | mbx 2.0.0 |
| --- | --- | --- | --- |
| Unchanged | 5.179 | 5.310 | 1.611 |
| Leaf-comment commit | 14.884 | 13.907 | 4.961 |
| Core-comment commit | 13.955 | 13.948 | 4.325 |

Candidate/baseline median paired ratios are 1.0090/0.9961/0.9986, with 2/5, 3/5 and 4/5 wins. Ratios of medians are 1.0253/0.9344/0.9995. The leaf ratio of medians looks better than the paired result; these five rounds do not establish a useful general speedup. Candidate/mbx ratios of medians remain 3.2961/2.8033/3.2250. `summary.json` preserves build-only medians and ranges. No build p95, parity or peak-memory result is claimed.

## Thread creation and remaining CPU work

Separate `strace -f -k -b execve -e trace=clone,clone3` captures count 726 baseline progress-ticker thread creations and zero candidate ticker threads. Tokio thread creations are 37/36; each executable creates ten subprocesses and one other thread. These are creations over a run, not simultaneous live-thread counts. The baseline panel was hidden by terminal policy, but its renderer still allocated spinners and started tickers. Normalizing suppression to that same policy removes the unnecessary work without disabling completion output. The verifier compares completion-line target/result multisets in all 15 pairs, checks action hits and rejects reporter-lag warnings.

The earlier same-binary quiet ablation, kept under `ablation/`, has n=3 default/quiet build medians 5.069/5.133 s and unpack-plus-build medians 5.254/5.314 s. Quiet also disables the reporter, so it is not an isolated ticker-latency experiment. Its separate thread capture has zero ticker threads. It supplies no elapsed-time win.

The new baseline/candidate user-CPU profiles attribute 43.55%/47.97% to `DeferredState::apply_expansion`. Nested validation accounts for 14.39%/14.49%, scheduler reconstruction for 12.03%/13.83%, and reachability reconstruction for 5.46%/5.05%. Parent and child shares overlap. Resource-pool frames account for 1.74%/2.31%; dependency-input assembly 6.70%/6.48%; decompression 8.19%/9.44%. These are inclusive sampled user-CPU shares, not wall-time attribution or a predicted speedup. Unknown/incomplete stacks and kernel/wait time limit attribution. Removing thread creations alone did not close the measured gap, and adding parallelism must retain resource admission, integrity and cancellation behavior.

`inputs/profile-analysis.py` is copied unchanged from the earlier retained remaining-profile diagnostic. `verify.py` regenerates `cpu-summary.json` from symbolic stacks, separate from ordinary timing. Raw perf files contain process-stack memory and stay outside review exports.

## Correctness and validation

`python3 verify.py` passes 53 primary builds, 15 alternating triplets, matching embedded commits/help/completion lines, semantic changes and reverts against clean Cargo, action counts and four separate profiles. It also checks six ablation builds and one separate quiet thread profile. Unchanged Struo consumers hit 845/845 actions; leaf/core consumers miss 16. These checks do not establish whole-editor or full compiler-command equivalence.

The normal optimized release build passes, as do strict release CLI Clippy/all targets, formatting and diff checks. The pinned candidate passes `STRUO_BIN=/home/user/fresh-cache-bench/struo-hidden-tickers-51efc171 mise exec -- shellspec spec/cli_surface_spec.sh spec/graph_action_spec.sh`: 20 examples, zero failures. No Rust unit suite was executed for this ticker source; Clippy compiled test targets. Earlier descriptor-source test counts do not cover it. No Tuist project configuration exists.

Historical work, registry sources and original mise installs were temporarily PAX-archived and compared to preserve mbx disk headroom. After measurement, disposable benchmark outputs/caches/logs were removed, originals restored with permissions/ACLs/xattrs, and both archives compared successfully. Validation logs and archive hashes remain. Temporary backup archives were removed only after comparison. No timed failure or sample was omitted.

## Evidence and delivery

`inputs/`, `meta.json`, per-variant samples/raw output/session logs, symbolic profiles, thread traces, validation logs and offline verifiers retain exact provenance. The two rejected path experiments remain separate populations with their own patches and failures. The reporter fix and earlier memo candidate remain uncommitted and unpushed in `/home/user/struo-memo-source`; no publication, animation, Codex/Bazel comparison or import of the separate validation patch occurred.
