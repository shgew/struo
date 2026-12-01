# Scoped metadata for Jest and Vitest

Graph resolution already compiles a scoped built-in prelude. The pre-test and
post-test portable bindings and test-manifest metadata took a different path:
they constructed full-workspace analysis engines. Those callers now scope
built-in compilation to the required kinds, including the transitive graph
dependencies of a portable binding. Workspace modules and unresolvable scopes
still use the full prelude. The portable implementation digest still hashes
the full input; each engine loads fresh host observations.

The [construction-only control](component-1acf1903.tsv) ran at
`1acf1903a3bf8775c3a5dcf4903a24586e94e6af`. The five columns are pair, mode,
constructor index within a fresh process, milliseconds and source bytes.
Across seven alternating pairs, the first full construction took 234.8 ms
median (3.57 MB of source), and the first scoped Jest/Vitest construction
took 6.1 ms (79 KB). Subsequent full constructions already reused their
compiled module. This control does not time host probes or test execution.
The [probe source](component-1acf1903.rs.txt) shows exactly what was timed.

## Whole CLI comparison

The optimized binaries were built with the same pinned Rust toolchain using
`CARGO_PROFILE_RELEASE_DEBUG=0 mise exec -- cargo build --locked --release -p struo-cli -j 6`.
Run `benchmarks/warm-loop/javascript/run.mjs` with the two binaries, a new
output directory, `20 --cli-only`, and both source revisions in the
environment. Installs and seeds are untimed. The two Struo roots and native
root have separate `node_modules`, homes and cache state; the order rotates
each round. The same 64-case fixture gets an assertion and case-name edit,
then an unchanged repeat. Each Struo run uses the local cache, a 768 MiB
budget, two CPU slots and no change tracker. Native repeats run the tests;
only Struo can hit the result cache. The harness checks native and normalized
case identities and statuses, Struo hits and misses, and matching generated
adapters. This fixture does not time dependency acquisition, a remote cache,
or a production workspace.

| Scenario | Baseline median / p95 | Scoped median / p95 | Native median / p95 | Paired scoped − baseline | Losses vs baseline / native |
| --- | ---: | ---: | ---: | ---: | ---: |
| Jest edit | 1163.3 / 1224.1 | 941.5 / 985.9 | 184.6 / 188.3 | −225.6 | 0/20 / 20/20 |
| Jest unchanged | 930.0 / 967.4 | 701.9 / 713.8 | 183.6 / 191.3 | −228.8 | 0/20 / 20/20 |
| Vitest edit | 1147.1 / 1173.2 | 921.7 / 991.9 | 233.5 / 238.0 | −227.0 | 0/20 / 20/20 |
| Vitest unchanged | 894.9 / 907.6 | 668.1 / 716.3 | 232.1 / 236.3 | −225.8 | 0/20 / 20/20 |

All times are milliseconds; p95 is exploratory. All 249 commands completed,
including 3 installs and 6 seeds. Each timed scenario has 20 pairs against
each comparator. This is a repeatable win over the previous Struo release
build, not native parity. The [binary and source pins](meta.json),
[summary](summary.json), [samples](samples.json), and
[raw commands](commands.jsonl.gz) retain the full comparison and losses.
The [measured patch](candidate.patch.gz) can be applied to the pinned baseline
to rebuild the candidate independently of subsequent rebases.

## Portable compatibility

On the two pinned binaries, the Jest-only plan and the mixed Jest/ShellSpec
plan matched byte for byte. The candidate accepted the baseline's two
sharded Jest batches on an independently installed worker, with no local test
manifest; both exact cases passed. Changing only an inherited environment
variable or only a source file rejected the old plan as stale before execution.
The [compatibility archive](compatibility.tar.gz) retains the script, plans,
worker result and stale-input errors. This check used 1536 MiB and two CPU
slots. An earlier 768 MiB smoke reached the existing loading-memory admission
limit for the two-batch worker; the timed single-target fixture uses 768 MiB.

## ShellSpec consumer control

`benchmarks/warm-loop/shell-orchestration.py` used the same checksummed
release binaries and ShellSpec 0.28.1, with 20 pairs and `--trace`. The
harness checked the actual normalized case, native log, and root `.shellspec`
output format. Trace samples are separate from timings.

| Scenario | Baseline median / p95 | Scoped median / p95 | Native median / p95 | Losses vs baseline / native |
| --- | ---: | ---: | ---: | ---: |
| ShellSpec unchanged | 242.18 / 261.61 | 36.36 / 39.00 | 126.44 / 128.28 | 0/20 / 0/20 |
| ShellSpec edit | 372.41 / 377.93 | 165.50 / 167.52 | 126.75 / 128.00 | 0/20 / 20/20 |
| Script unchanged | 7.57 / 8.17 | 7.53 / 8.49 | 0.51 / 0.60 | 13/20 / 20/20 |
| Script edit | 8.18 / 8.57 | 7.99 / 8.48 | 0.48 / 0.49 | 9/20 / 20/20 |

Times are milliseconds; p95 is exploratory. The paired ShellSpec gain was
206 ms in both scenarios. The unchanged result was a Struo cache hit, not a
faster execution of ShellSpec. The direct script control did not use test
metadata and showed no clear improvement. See the [raw ShellSpec archive](shellspec.tar.gz)
for all 250 observations, including seeds, losses and traces. An earlier
attempt was excluded because rebuilding on a different base overwrote the
candidate at its Cargo artifact path; the rerun used separate copies and
verified both checksums against the JavaScript comparison.
