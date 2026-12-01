# Native-build watcher journal control

Keeping the latest change per path preserves graph reuse after repeated
native-build writes. In three diagnostic trials per phase, median Struo time
fell from 1.556 s to 1.242 s, a 20.2% reduction. This small sequential control
does not establish general build-speed parity.

## Method

On 2026-11-28, the same final Struo main executable built the prepared Helix
checkout in both phases. Each trial recorded the watcher's position, appended
two core comments with a Cargo build after each, queried changes since that
position, then timed Struo. Both phases used Cargo/rustc 1.99.0 and Helix
`1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, with seeded independent compiler
state, a 2 GiB Struo state budget and no network or snapshot restoration.

The first phase used the already-running old watcher daemon. After confirming
its PID and checksum, the experiment stopped that daemon and let the final
executable start a new one for the second phase. Only the watcher executable
changed between phases; the main executable did not. Source comments and
compiler history accumulated across trials and phases.

| Observation | Old event journal | Latest-change-per-path journal |
| --- | --- | --- |
| Source events per trial | 27,715 to 28,255 | 27,837 to 28,057 |
| Complete change lists | 0 of 3 | 3 of 3 |
| Actual source edit present in returned list | No list available | 3 of 3 |
| Derived graph reused | 0 of 3 | 3 of 3 |
| Struo wall seconds | 1.556, 1.526, 1.594 | 1.250, 1.242, 1.226 |

The old journal retained 16,384 events. Repeated writes to native artifacts
evicted source history, forcing conservative graph derivation. The new journal
retains the latest generation of at most 16,384 distinct paths per stream.
The new daemon returned 10,523 to 10,780 known source paths, including
`helix-core/src/lib.rs`. Unknown events, gaps and distinct-path eviction still
invalidate any query whose history is incomplete. Source and output streams
remain independent.

## Evidence and limits

`summary.json` contains timings and observations. `raw.tar.gz` includes both
phases' raw watcher responses, native build output and Struo logs.
`provenance/` retains the exact control script, the two executable checksums
and the main executable's source patch. The script names its original
checkout and socket; adapt those paths before repeating it.

`regression-before.log` records the failing repeated-event regression on the
old journal; `tests-after.log` records the passing watcher suite. A scoped
read-only review found no incomplete-history certification or distinct-path
bound violation. It did not verify operating-system watcher delivery.

This is a control for journal continuity under a native-build event burst,
not a statistical comparison with Cargo or a high-latency cache benchmark.
The old daemon also predates other main-executable optimizations, although
its role here is limited to delivering watcher snapshots. The independent
repeated-event regression and returned change lists identify the journal
failure without relying on timings alone.
