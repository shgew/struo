# Rejected CMake tree metadata probe change

Built the optimized Linux release at `27fc5acc62075e624a6c910accce0e7c4a95fc33` and traced four no-op replays on pinned zlib 1.3.1. The first replay reconfigured. In the subsequent three traces, the first Ninja discovery query started 27.52–31.37 ms after Struo launched, and the exported-tree driver started at 56.15–59.53 ms. These are process-trace offsets, not untraced wall times.

[Ninja's dirty scan](https://github.com/ninja-build/ninja/blob/v1.13.2/src/graph.cc) walks edges, so an idle result cannot replace Struo's walk for undeclared configure and custom-command inputs. The trial kept the walk and used a nonempty CMake `file(TIMESTAMP)` result to avoid the separate `EXISTS` probe for ordinary files. It still checked for directories and fell back to `EXISTS` when the timestamp was empty. Both variants preserved the exported marker and all four stamp contents and modification times on every replay.

[Raw driver-only no-op pairs](driver-pairs.json) retain the seed and all 24 alternating pairs. The original ran at **12.318 / 13.356 ms** median / exploratory nearest-rank p95, versus **12.987 / 14.517 ms** for the trial. The trial lost 18 pairs. It did not warrant a runtime patch or a full paired measurement against native.
