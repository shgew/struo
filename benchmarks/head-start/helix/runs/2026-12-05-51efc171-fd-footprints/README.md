# Descriptor path experiment

The descriptor fast path reduces filesystem probes but does not establish a useful overall build improvement. It is rejected. The thread-creation diagnostic instead identifies hidden progress tickers as a separate avoidable resource cost.

## Identity and reproduction

`meta.json` captures the current host, exact source/binary hashes, fetched main, fixture branches and commands. The unpublished source is Struo `51efc171e155643d295aac464cefb42c3205068c` plus `inputs/candidate.patch`, including prior memo/directory-reuse/Cargo-frontier changes. Candidate SHA-256 is `205419bd249f7973cfe6db77c67f5d629ebec7b63cb05d446cc3892c20f7ca72`; source patch SHA-256 is `f2ff38d33efa455ccaac09ccd072d32976e413c26956f0a0bd171b1c588f6179`. Fetched main `9130f862f385b429a3f067736bbd651eb6c8d589` adds workflow/fixture/spec changes, not runtime changes. No other thread's unpublished validation or scheduler patch is included.

`execute.sh` records the executed protocol. Each observation gets a fresh same-path checkout and an independently restored per-tool local-cache archive, unpacked from RAM to disk. Unpack and build are timed separately, native incremental/profile defaults are retained, dependencies are prefetched offline, and OS caches are unflushed. Three tools reverse order on even rounds. No compilation, rendering or profiling runs alongside ordinary observations. The descriptor candidate uses the normal command, not `--quiet`.

This is fresh-consumer local-cache restoration, not warm-local edits, cold-clean parity or network/cloud-cache evidence. mbx restores managed Cargo target/compiler state; Struo restores CAS/action/analysis data. `inputs/meta.json` is historical provenance only; the current metadata is `meta.json`.

## Results

Median unpack-plus-build seconds, n=5 per cell:

| Fresh consumer | Memo baseline | Descriptor candidate | mbx 2.0.0 |
| --- | --- | --- | --- |
| Unchanged | 5.612 | 5.731 | 2.199 |
| Leaf-comment commit | 17.230 | 17.922 | 6.541 |
| Core-comment commit | 17.358 | 16.640 | 5.482 |

Candidate/baseline median paired ratios are 1.0070/1.0333/0.9948, with 1/5, 2/5 and 4/5 wins. The candidate loses every mbx pair. Candidate/mbx ratios of medians are 2.6062/2.7399/3.0354. `summary.json` retains build-only medians and full ranges. Five samples do not establish build p95, parity or equivalence.

The candidate reduces readlink calls from 2,752,542 to 2,013,103 but increases statx from 642,804 to 854,486 and openat from 180,278 to 286,842. Total calls across the selected syscall set decrease from 3,874,041 to 3,570,246. Descriptor opening/closing and identity checks offset part of the removed prefix work. The separate CPU wrappers take 5.937/5.947 s, baseline/candidate, n=1 each. Traced durations and summed futex waits are not wall-time attribution; concurrent waiter times overlap.

Excluded seed-build costs, n=1: baseline 25.313 s, candidate 23.164 s, mbx 19.833 s. Archive creation costs 0.163/0.170/1.818 s. Compressed archives are 286,409,568/286,378,453/674,026,052 bytes. Acquisition before seeding is prefetched and unmeasured. No tool cache-policy override is used; the verifier checks every mbx after-build free-space observation against its default 5-GiB threshold. Smaller archives do not prove lower process memory.

## Thread diagnostic

`diagnose.py before threads` uses `strace -f -k -b execve -e trace=clone,clone3` on an unchanged all-hit consumer. `analyze-threads.py` joins unfinished/resumed syscalls and classifies successful creation stacks. It reports 717 progress-ticker threads, 37 Tokio threads, one other thread and ten subprocesses. All 845 actions hit. Thus these hundreds of creations are not compiler jobs or proof of excessive action parallelism.

The source draws the progress panel only when terminal policy permits it, but `RenderState` previously checked only the explicit quiet option before allocating spinners and starting their ticker threads. The separate `hidden-tickers` experiment tests that policy mismatch; its results must not be pooled here.

## Correctness and scope

`python3 verify.py` checks 54 builds, 15 alternating triplets, matching commits/help, semantic changes and reverts against clean Cargo, action counts and four separate CPU/syscall profiles. The additional thread-stack capture is a fifth successful profile, checked separately. Main unchanged runs hit 845/845 actions; leaf/core runs miss 16. No whole-editor, compiler-equivalence, dependency-option or removed-source controls are newly claimed.

This rejected source passes 293 graph-analysis tests (seven ignored), 57 deferred-graph tests, strict release CLI Clippy/all targets, formatting and diff checks. These test counts are not coverage of a later ticker-policy source. The initial format-check difference and normal future-compatibility warning remain in validation logs. There are no failed or omitted timed observations.

Before measurement, historical work/diagnostics, Cargo registry sources and mise installs were PAX-archived, compared and temporarily removed to maintain disk headroom. They were restored with archived permissions/ACLs/xattrs and compared after the final thread diagnostic. Restoration logs live in the subsequent hidden-ticker run. This changes setup disk occupancy, not tool cache policy, workload or timed source/output placement. The build target was disposable and removed before timing.

## Evidence and delivery

Exact source, fixture bundle, harness, raw observations/help/session logs, symbolic profiles, thread stacks and verifiers are retained. Raw perf process-stack memory is excluded from review exports. The descriptor source and its test-only dependency/alias/FIFO tests were reverted after rejection. The earlier memo candidate remains uncommitted and unpushed. No commit, push, merge or animation was performed.
