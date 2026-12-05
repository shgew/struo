# Helix fresh-checkout cache restores

This experiment measures fresh-checkout reuse in Struo's default shared-cache
mode. It is separate from the warm incremental-edit comparison and the
workspace-private fresh-checkout control in the sibling cache-focus run.

## Pinned inputs and reproduction

The source pin is published main `9cbebd571412f7b9af0484468f806508716caa5c`.
The executable is the retained local release build from the dependency-input
recovery, SHA-256
`7af6d732fb85470ee3c2b79f8c31d3895e25107a45be6fa21a3184f06ae73105`.
Its original source is `283af68e` plus the retained recovery patch, published
as `87c02a0c`. The driver verifies that Cargo manifests, lockfile and Rust
sources have not changed between that publication and the new main pin.
This is a source-build diagnostic, not a downloaded tagged release comparison.

Helix is pinned to `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`.
Both tools build only helix-term's hx binary, dev profile with debug=0,
automatic grammar builds disabled, and the same source setup and lockfile.
The native Cargo command preserves incremental defaults. Struo uses its
default stateless mode, with local_execution_state explicitly disabled;
neither route receives existing compiler state or outputs.

The host is the same Linux AMD EPYC orb as the warm comparison, with 16
visible CPUs and approximately 16 GiB memory. Both routes use CPU affinity
0-7; Cargo uses eight jobs and Struo eight slots and a 6-GiB scheduling
budget, not an RSS limit. Rust and Cargo are 1.100.1. Metadata retains
versions, CPU details, commands, relevant environment and exact fixture pin.
No renders, browsers or competing builds run alongside timing.

The driver clones each observation into the same disposable path after
removing the previous checkout, local action cache and native target directory.
It restores a fixed original filesystem-store seed outside the timer. Hardlink
snapshots keep seed objects read-only; the driver compares full SHA-256
manifests before and after. This is a same-orb file provider, not a cloud or
network-latency experiment. The OS page cache stays warm. Native dependencies
are prefetched and timed native builds use offline mode. Struo's timer includes
its source/output restoration and graph work.

Five interleaved pairs cover unchanged sources, a unique leaf comment and a
unique core comment. Tool order alternates each round. The source edits affect
helix-term's commands module and helix-core's library root. A separate semantic
change modifies the printed version prefix; the revert restores the original
source. Each tool receives a fresh checkout for those controls too.

The exact executed driver is run.py. It refuses existing results and state;
use new paths to repeat the experiment. It depends on the retained pinned
executable, original Helix checkout and native dependency source store named
in metadata. The setup patch comes from the recovery experiment.

## Results

Cargo wins all three fresh-checkout cells despite high cache hit rates.
Medians and observed ranges are seconds, with five observations per tool:

| Scenario | Cargo median (range) | Struo median (range) | Struo/Cargo | Action hits |
| --- | --- | --- | --- | --- |
| Unchanged sources | 21.960 (20.461-23.127) | 30.905 (30.620-34.073) | 1.407 | 845/845 |
| Novel leaf comment | 21.358 (19.512-22.751) | 37.442 (33.373-43.895) | 1.753 | 841/845 |
| Novel core comment | 22.099 (19.673-23.122) | 41.844 (38.005-51.243) | 1.893 | 837/845 |

Each hit count is identical across that cell's five Struo observations.
Unchanged builds spawn zero local build commands; leaf builds spawn four and
core builds eight. An all-hit action cache does not make the complete fresh
restore faster than Cargo here. This experiment does not isolate the cause
of the remaining graph/restoration overhead or attribute it to a commit.

The Struo seed costs 58.908 seconds, excluded from the race timings.
Additional native prefetch costs 0.080 seconds; acquisition of its existing
dependency source store is not remeasured. The separate semantic control
costs Cargo 34.279 / Struo 40.378 seconds, with 842/845 Struo hits; the revert
costs Cargo 28.104 / Struo 37.988 seconds with 845/845 hits. Each has only
one observation and remains separate from the main cells. Native control
times drift above the main-cell range, so these blocks do not establish a
causal multiplier between default and private-state modes.

The independent check verifies 35 successful builds and 17 matching
version/help pairs, semantic change/revert, action counts, retained seed
validation and exact summary regeneration. No timed failures are omitted.
An independent post-run SHA-256 pass also matches all 3,130 seed files against
the original manifest; seed-recheck.json retains that result.
The sibling opt-in private-state control remains slower too: fresh median
Cargo 20.211 / Struo 43.930 seconds, with 821 hits and 24 misses. The earlier
already-built leaf loss remains a separate n=20 population, Cargo 1.469 /
Struo 2.338 seconds. Neither is pooled with these five-pair restores.

## Correctness and limitations

The independent sibling cache-focus/check.py verifies every status, version
and help output, paired equality, semantic change/revert prefixes, retained
artifact hashes, action hit/miss counts and exact summary regeneration.
The timing driver also verifies the seed remains unchanged. These checks do
not establish full editor behavior, byte-identical artifacts or correctness
for dependency, compiler-option and removed-source changes.

Acquisition of the reused native dependency store and installation/building
of the toolchains are not remeasured. Additional prefetch, checkout/setup,
cache seeding, seed reset and output checks stay outside the race timers.
The Struo seed cost is retained as its own observation, not hidden in a no-op.
Five observations per cell support medians and ranges, not a build p95 or
native parity. Comment edits can preserve intermediate compiler metadata.

The sibling private-state run retains the opt-in warm-edit configuration.
That mode deliberately keeps stateful workspace results private, while pure
prerequisites remain shareable. Do not pool those observations with this
default-mode population or call them all-cache-hit restores.

## Evidence

Metadata, setup, preparation cost, all samples, stdout/stderr, executable
version/help outputs, compressed session logs and seed manifest remain in
this directory. summary.json is the driver's result; accepted-summary.json
and check.json come from the independent checker. No failed observation or
alternative mode is silently discarded. The sibling run also retains three
preflight failures and its executed original script.
