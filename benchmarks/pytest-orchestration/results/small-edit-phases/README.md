# Three-file pytest edit: fixed costs

Seven stock warm edits plus seven separate syscall-traced edits after one
seed, on Linux CPUs 0–7. This used the same `ec5e235e216f28c7ef9fe4c8167b99abdc2e15b1`
release build, Python 3.12.3, pytest 8.3.5 and 512 MiB limit as the
[scoped metadata comparison](../scoped-metadata/). The harness verified the
exact current cases, an action miss, one suite subprocess and a newly bound
manifest for each edit. All source edits were distinct.

| Stock phase, from session-log timestamps | Median | Range |
| --- | ---: | ---: |
| Session start through cached schemas | 11.41 ms | 11.31–11.82 ms |
| Cached schemas through action analysis entry | 70.35 ms | 69.27–72.49 ms |
| Action analysis and preparation | 59.94 ms | 58.78–60.59 ms |
| Pytest subprocess | 75.36 ms | 74.16–76.34 ms |
| Output capture and action completion | 0.92 ms | 0.70–1.01 ms |
| Action completion through fresh graph configuration | 60.22 ms | 58.57–64.07 ms |
| Fresh graph configuration through result publication | 65.12 ms | 64.50–65.51 ms |
| Result publication and reporter drain | 0.19 ms | 0.17–0.22 ms |
| Whole command (external timer) | 346.76 ms | 343.34–351.39 ms |

`strace -f -qq -ttt -T -s 256 -e trace=execve,wait4` places one fresh
`import pytest` in each of the four large orchestration intervals. In order,
these are the pre-run fingerprint, action lowering, manifest derivation and
post-run fingerprint. Tracing inflated total median wall time to 541 ms.
The import medians under tracing were 81–83 ms each; these are not stock
import timings. The four enclosing stock phases add up to about 256 ms,
which includes all other work in those intervals. At seven samples, neither
series estimates p95. The paired benchmark is the native comparison.

## Why not remove the manifest probe?

An interpreter wrapper outside the workspace seeded a bound manifest, then
was armed for an unchanged action-cache hit. It delegated all invocations
to the pinned Python. The third pytest version probe returned `8.3.5` and
then wrote a sibling module outside the workspace. The fourth imported that
module and returned `99.23.1`. Struo restored the exact prior artifacts
without running the suite and withheld the discovery fingerprint. The
counterexample uses an interpreter executable the target already supports;
it requires neither concurrent writers nor a test-body mutation. Keeping
only the before/after fingerprints and the action analysis is not sufficient
to justify removing manifest metadata evaluation for arbitrary interpreters.
This diagnostic did not run a product mutant.

`raw.tar.gz` holds the seed, seven stock runs, seven traced runs and the
mutable-wrapper control, including wrapper source, observed probe answers
and the resulting manifest. Each phase is the difference between consecutive
session timestamps; the raw sample JSON holds the external wall times.
No product checks or command invocations changed in the measured binary.

## Separating probe time from its enclosing phases

Twenty alternating three-file warm edits per arm on the same pinned binary,
with independent checkouts and caches. The stock arm invoked Python directly.
The diagnostic arm used a Bash wrapper that timed the unmodified `--version`
and `-c 'import pytest; print(pytest.__version__)'` invocations with
`EPOCHREALTIME`, and `exec`ed all other invocations. Every edit ran the full
suite once, checked exact IDs and published a fresh bound manifest. The
diagnostic verified that each probe pair fell wholly inside its expected
session interval on all 20 edits.

| Diagnostic interval | Median wall | Median probe subprocesses | Median residual |
| --- | ---: | ---: | ---: |
| Graph setup and pre-run fingerprint | 76.30 ms | 61.31 ms | 15.05 ms |
| Action analysis and preparation | 66.17 ms | 61.46 ms | 4.72 ms |
| Manifest derivation through fresh graph configuration | 66.82 ms | 61.44 ms | 5.22 ms |
| Fresh graph configuration through result publication | 71.29 ms | 61.14 ms | 9.80 ms |

Residuals are computed per edit before taking the median. They include the
wrapper's own time outside the timed child processes. The wrapped command
took 380.08 ms at the median versus 374.47 ms for stock. This is diagnostic
attribution, not a product speedup or a native comparison. The original
native comparison is linked above.

The 60–65 ms phase labels from the first profile do not describe 60–65 ms
of optimizable non-probe overhead. The largest residual here is in shared
graph setup and the pre-run fingerprint; the post-run residual also includes
fresh graph loading, input hashing and additional manifest/report work. No
one operation owns the measured residual. Action prep and publication do
not justify dropping any probe or reusing a freshness observation.

`probe-wall.tar.gz` contains the stock and wrapped samples, session logs,
probe timestamps, wrapper source and the derived summary.
