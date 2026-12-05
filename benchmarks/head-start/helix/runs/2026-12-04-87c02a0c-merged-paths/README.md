# Pre-collection baseline and rejected source

This directory retains the initial 146-build baseline and the first candidate's source, build and test evidence. The comparison moved to the sibling `merged-paths-reprimed` directory after disk headroom approached the unchanged 800-MiB safety guard. No timing failed or was overwritten here.

Run `mise exec -- python3 check.py before` to verify 73 matching version/help pairs, five semantic changes and five reverts. This baseline does not supply a candidate comparison. The next experiment collected the local disposable CAS once to 5 GiB outside timing, repeated the baseline and re-primed every block. Active compiler-state and cache placement did not move.

The rejected general merged-input cache's normal release SHA-256 is `65fd22563f65332eaab88c982cb9ea147eb25d297f06935b8531702c059d7318`. The previous executable is `341192bff312ed7d2a869f3c8a7ab38b07a1c36999245422a772415fcc4563ea`. Both are unpublished local builds of base 87c02a0c plus their retained patches, not latest published main.

Fresh graph-analysis tests passed 292, with seven ignored. Strict release CLI Clippy passed. Deferred-graph integration passed 56 and failed the existing low-memory handoff expectation. `verification/handoff-control.py` reproduces the same successful exit and `ranran` marker with both pinned normal executables. These results cover this rejected source, not later candidates.

`storage-layout.json` records lossless archival of inactive diagnostics before timing. `temporary-runs.json` and `temporary-storage.json` record temporary relocation of inactive evidence to tmpfs. `temporary-restoration.json` verifies restoration of 13 directories, 5,843 file hashes and 37 individual reports. No temporary evidence remains dependent on tmpfs. This experiment makes no peak-memory claim.
