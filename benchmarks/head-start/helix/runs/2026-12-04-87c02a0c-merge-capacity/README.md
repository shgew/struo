# Superseded allocation prototype

This source passed 292 graph-analysis tests with seven ignored, but strict release CLI Clippy failed `too_many_lines` at 104/100. The later sibling `merge-capacity-final` experiment restores the original uncached-group merge and shortens local digest bindings to meet the limit without suppressing it.

The prototype's normal release SHA-256 is `8539e6592f2c8d9d9877cb941dab08961f03891302c9f23f401574bf1a7c207a`. It is not the later candidate. `pins.json`, `source.patch`, `incremental.patch`, build output and failing Clippy output preserve its provenance.

The baseline completes 146 successful builds and passes `check.py before`. The candidate also executes 146 successful builds, 73 matching version/help pairs and five semantic changes/reverts. Its final live-source guard fails because the lint fix changes the source during that block. No after block runs. Raw timings, patches, logs and outputs remain intact; the candidate lacks final validation and graph inventory and does not support a complete comparative result. No command failure or outlier was hidden. The final experiment uses a new source snapshot, executable and edit namespace.

`cache-gc.json` records collection of the disposable local CAS to 5 GiB before these blocks. Cache/compiler physical placement is unchanged. This is warm-local state, not fresh CI restoration. Do not reuse these prototype tests or timings as evidence for the final source.
