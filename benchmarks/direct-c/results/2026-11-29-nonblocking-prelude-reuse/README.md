The first nonblocking scoped-prelude reuse trial used optimized builds from
`74a9f73b` and the patch in `raw.tar.gz`. The data include 20 paired rounds
per scenario, with exploratory nearest-rank p95s. This version still tried
the mutex on every execution constructor call. It was not shipped.

ShellSpec no-op and warm edit both won 20/20 pairs (median paired changes
−4.325 and −5.775 ms). Direct C no-op and semantic edit won 6/20 each
(+0.187 and +0.852 ms); the C++ comment edit won 11/20 (−1.025 ms).
The annotated-script no-op and warm edit won 4/20 and 8/20. These losses
are controls, not proof of an effect from the mutex: the no-op receipt
bypasses the constructor entirely, and direct C starts without a scoped
metadata cache entry.
