# Literal native-project markers in pytest graph loading

This patch removes wildcard-expansion work around literal, slash-free native
project markers. It still checks the same full path with `symlink_metadata`.
Using a directory listing to rule out names was rejected: filesystem aliases
can differ from listed names, and a previously opened directory can be renamed
or replaced at its path. The patch does not reduce the syscall count or reuse
membership evidence. In the earlier traced seed, the same absent marker was
probed six times before pytest opened the adapter and five times after pytest
wrote its results. See [trace boundaries](scan-boundaries.txt) and [the original
trace](../graph-loading-profile/).

Paired Linux release builds, Rust 1.99.0, Python 3.12.3, pytest 8.3.5, CPUs 0–7,
tmpfs fixtures and a 512 MiB Struo budget. The baseline is
`7fa8b6d51e2b35a9cb2291c3e48dfafda49f4f67`; the candidate is that same revision
plus [the exact patch](directory-literal.patch.gz). Both binaries were built with
`CARGO_PROFILE_RELEASE_STRIP=debuginfo taskset -c 0-7 mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 4`.
Run the existing harness with `--wide-files 2500 --pairs 20 --upgrade-cache hit
--require-bound-manifest` under the same affinity. The harness uses separate
roots and cache state for each tool, rotates tool order, and removes each Struo
discovery manifest before timing a newly bound one. Native pytest always reruns
the tests; it is not a cache-hit or restore equivalent.

Seconds, median / exploratory nearest-rank p95. The paired percentage is the
median of the per-round after/before ratios, not the ratio of medians.

| Suite / case | Before | After | Native pytest | Paired change | After slower |
| --- | ---: | ---: | ---: | ---: | ---: |
| Small edit | 0.586 / 0.620 | 0.585 / 0.635 | 0.075 / 0.081 | +0.05% | 10/20 |
| Small hit | 0.505 / 0.523 | 0.506 / 0.523 | 0.075 / 0.076 | −0.04% | 9/20 |
| Small restore | 0.507 / 0.529 | 0.504 / 0.550 | 0.074 / 0.076 | −0.24% | 8/20 |
| Wide edit | 4.510 / 4.917 | 4.489 / 4.868 | 3.755 / 4.043 | −0.76% | 4/20 |
| Wide hit | 1.777 / 2.077 | 1.749 / 1.987 | 3.772 / 3.973 | −2.08% | 3/20 |
| Wide restore | 1.774 / 2.027 | 1.741 / 1.972 | 3.752 / 4.053 | −1.68% | 4/20 |

Wide edit remains slower than native. The small medians are effectively flat;
small edit and restore tails were slower here. These are exploratory tails
from 20 observations, not a claim of tail improvement across hosts.

All 360 timed invocations passed the harness checks. Struo ran pytest once on
each edit and zero times on hits/restores; exact passed IDs, file-granular
sharding and a newly bound manifest were checked in each Struo sample. The
upgrade reused identical cached artifacts, and a declared config edit reran
pytest. The 12 Linux discovery tests cover the existing stop/descend and memory
rules plus marker addition, removal, a case-only rename, an intermediate
symlink and rejection of a final symlink. The rename exercised the
case-sensitive branch on this host; the adversarial review confirmed that the
candidate delegates case aliases and permission checks to the same filesystem
operation as the baseline. The unprivileged CMake discovery control found the
same target with a searchable ancestor and failed identically after removing
search permission. All 11 focused pytest Shellspec examples passed on the
candidate release, including host import invalidation and relocated replay.

[Build pins](meta.json), [environment](environment.txt), [samples](samples.jsonl),
[summary](summary.json), [invalidation](invalidation.json), [discovery tests](discovery-tests.txt),
[permission control](permission.txt), [Shellspec](shellspec.txt), and [raw evidence](raw.tar.gz)
are retained. The raw archive was compared against the original files.
