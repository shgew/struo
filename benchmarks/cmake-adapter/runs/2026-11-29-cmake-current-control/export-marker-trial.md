# Rejected exported-tree marker trial

The exported CMake tree and its product copy deliberately bypass the action cache. On a no-op the tree driver takes the lock and validates declared content, source-tree metadata, Ninja work and compiler identity. It skips configure and build, but the executor clears the marker output directory and the driver writes the same marker again. The copy reads the live tree under the lock. The [copy freshness control](copy-freshness.json) replaced a native executable while preserving its timestamps: Ninja remained idle and the marker hash was unchanged, but the staged executable had to change. The marker alone is not a safe copy cache key.

The [trial patch](marker-trial.patch.gz) retained the marker on an idle export-only tree after the same checks. The focused ShellSpec failed on the baseline with `no-op rewrote struo-build-tree` and passed on the trial, also checking missing and corrupted marker repair. Adversarial review found that repair opened preexisting entries in place. The [hard-link reproduction](marker-hardlink.json) confirmed a write to the other name on the trial but not the baseline. Review also identified FIFO blocking and Windows newline handling. The whole trial was removed rather than weakening output cleanup for no demonstrated latency gain.

The [paired release matrix](marker-paired.json) retains all 24 samples per cell from pinned discovered zlib against native. Median / exploratory nearest-rank p95 in milliseconds:

| Scenario | Clean release | Marker trial | Native | Trial wins vs clean |
| --- | ---: | ---: | ---: | ---: |
| No-op | 67.58 / 70.90 | 67.93 / 70.37 | 2.54 / 3.09 | 15 / 24 |
| Warm edit | 110.36 / 112.38 | 109.76 / 111.97 | 31.80 / 33.86 | 18 / 24 |

Native won every pair. Recording the same marker is not what accounts for the 14 ms tree action.

## Fresh-derivation split

The [release split](derivation.json), [temporary instrumentation](derivation-instrumentation.patch.gz), and [raw logs](derivation-logs.tar.gz) cover 12 no-ops, 12 warm edits, a seed, and a revert. All 26 checked the staged library value. On a no-op, schema preparation took 1.09 ms median, expansion 16.22 ms, and final graph assembly 0.006 ms. Within expansion, the three Ninja queries and CTest took 4.34 and 1.90 ms respectively in process, including host-call overhead. Reading the reply took 0.15 ms; hashing configure inputs and listing the workspace took 0.59 and 0.31 ms, respectively. The remaining key encoding, environment digest and stamp check took 1.11 ms. Fingerprinting and reply reads are not the largest measured contributor. No timers or runtime changes were retained.
