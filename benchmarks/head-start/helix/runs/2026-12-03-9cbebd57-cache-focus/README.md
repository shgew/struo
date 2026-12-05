# Helix private-state fresh-checkout control

This run retains the opt-in local_execution_state setting from the earlier
warm incremental-edit comparison. Struo deliberately keeps stateful workspace
results private in that mode, while sharing pure prerequisites. A fresh
checkout therefore recompiles workspace crates instead of restoring all of
them from the shared seed. This is a partial-cache control, not an
all-cache-hit or cloud-cache result.

The sibling cache-restore README describes the common workload, pinned
executable, published source, host, resources, setup and isolation method.
This population uses the same binary and Helix pin, with
local_execution_state enabled and max_size set to 2GiB. Each observation
starts with an empty newly cloned workspace and native target directory;
the same original file-store seed is restored outside the timer. Five
interleaved pairs cover unchanged sources, novel leaf comments and novel core
comments. Native incremental defaults remain enabled.

## Results

Medians in seconds, five observations per tool per main cell:

| Fresh-checkout scenario | Cargo | Struo | Struo/Cargo |
| --- | --- | --- | --- |
| Unchanged sources | 20.211 | 43.930 | 2.174 |
| Novel leaf comment | 21.611 | 43.340 | 2.005 |
| Novel core comment | 20.390 | 43.645 | 2.141 |

The separate Struo seed costs 60.762 seconds. All 17 subsequent Struo builds,
including semantic and revert controls, report 821 hits and 24 misses across
845 cacheable actions, with 24 spawned commands. Cargo wins all three main
cells. The independent check verifies 35 successful builds, 17 matching
version/help pairs and the semantic change/revert, and reproduces the summary.
No build p95 is estimated from five observations. Raw ranges remain in the
summary; preparation costs stay outside the medians.

## Interpretation and evidence

The source boundary is intentional: the manifest reference says stateful
actions and dependent targets use workspace-local working results without
publishing those results to the shared cache. The action runner marks those
targets only when a local-state manager exists. Workspace action scoping
includes the manager's private workspace identity in the toolchain digest.
No runtime code or cache-safety contract was changed for this experiment.

run.py is the executed driver. check.py independently verifies all statuses,
paired outputs, semantic change/revert, action counts and exact summary
regeneration. The driver verifies the full seed manifest remains unchanged.
Raw outputs, compressed logs, all samples, preparation costs and metadata
remain here. Compare this mode separately from default shared-cache mode;
do not pool their medians or describe the opt-in mode as Struo's default.

Three preflight logs retain failures before the timed seed: a cross-filesystem
Git hardlink attempt and offline dependency preparation failures. The corrected
driver clones the original source with no hardlinks and performs an untimed
locked, target-specific fetch. No timed result was removed to correct those
preflight errors. Timed native builds remain offline.
