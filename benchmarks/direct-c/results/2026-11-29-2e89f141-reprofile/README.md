# Direct C release reprofile

Optimized Linux binaries at `26a43dbe` and `2e89f141`, with pinned zlib
`51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf` and Ninja 1.13.2. Both Struo
lanes used the filesystem tracker and deterministic archives. All 180
timed builds passed the action-count, checksum and linked-output checks.
This revision comparison does not isolate one patch.

| Scenario | `26a43dbe` | `2e89f141` | Ninja |
| --- | ---: | ---: | ---: |
| No change | 3.96 / 4.32 | 4.00 / 4.56 | 0.95 / 1.27 |
| C++ comment edit | 233.07 / 248.35 | 233.41 / 245.45 | 218.05 / 228.18 |
| C semantic edit | 56.11 / 58.15 | 54.17 / 57.99 | 28.66 / 30.52 |

Values are milliseconds, median / exploratory nearest-rank p95, with 20
samples per cell. The new baseline trails Ninja in all three lanes. The
no-op is 3.06 ms behind and the semantic edit is 25.51 ms behind by
difference of medians.

In three separate expanded-log diagnostics on `2e89f141`, no-op sessions
lasted 1.27 ms median inside the session log markers and reused the build
receipt. The separate file and process trace observed no child executables
on that no-op. This does not attribute the wall time outside those markers.

On semantic edits the median from receipt rejection to compile preparation
was 15.81 ms: 5.22 ms to the schema-cache hit, 5.84 ms from the hit to target
analysis, 2.51 ms for target analysis, and 2.35 ms from the end of analysis
to compile preparation. These are medians of separate intervals and need
not add to the whole. The compile and archive action intervals were
20.51 and 10.55 ms; those spans also include bookkeeping, so they are not
isolated compiler or archiver timings. The separate process trace observed
both version probes and one compile and archive. The pre-compile interval
is the first optimization target: split schema loading from source setup
and the target constructor before changing cache or invalidation rules.

[Provenance](meta.json), [samples](samples.json), [summary](summary.json),
and [raw baseline logs and separate diagnostics](raw.tar.gz). The archive
includes the diagnostic variant of `benchmarks/direct-c/paired.py` used
with `--pairs 3 --profile`; the 20-pair run used the original harness with
no debugger or syscall trace.

## Frontend phase split

Three separate semantic edits on the same `2e89f141` binary used GDB entry
and return breakpoints after seeding the workspace. Median elapsed times:

| Scope | ms | Included work |
| --- | ---: | --- |
| Full built-in source construction | 2.92 | Includes 1.81 ms for index evaluation |
| Persisted schema-cache hit | 1.70 | Record read, decode and conversion |
| Execution constructor | 2.75 | Includes 0.06 ms scoped source and 2.44 ms scoped Starlark compilation |

These are nested diagnostic scopes, not additive wall-time estimates.
The built-in index is the largest isolated source-construction expense.
The execution constructor still needs the index, so pre-concatenating the
source alone would not eliminate its evaluation. The
[breakpoint script and logs](frontend-phase-breakpoints.tar.gz) are separate
from the paired timing samples.
