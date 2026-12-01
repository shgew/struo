# Where the 2,500-file edit spends time

These are per-sample medians from the 20 `1acf1903` wide-edit CLI session
traces in `raw.tar.gz`, not new timed samples. The wall median was 4.812 s
versus 3.952 s for native pytest. Each row measures adjacent timestamps
in the same session. Medians do not necessarily add up to the wall median.

| From and to | Median |
| --- | ---: |
| Session start to capability analysis | 1,019 ms |
| Capability analysis to spawning pytest | 117 ms |
| Spawn to completion of the pytest subprocess | 2,840 ms |
| Subprocess completion to post-run configuration resolution | 135 ms |
| Post-run configuration resolution to publishing test results | 689 ms |
| Publishing test results to session finish | 3 ms |
| Timed process wall outside the logged session | 10 ms |

The pre-execution bucket also covers graph loading and the pre-run
discovery fingerprint. The capability and post-run buckets include version
probing; the output-capture bucket also covers the start of manifest
refresh. The separately traced four imports are not an additive row. The
captures identify graph/discovery setup and publication as larger leads
than late reporting, but do not separate globbing, hashing, graph loading
or Starlark evaluation inside those phases.

The fixture's native arm passes every declared file on pytest's command
line. Struo supplies those paths for configuration but uses directory
traversal for execution, so the subprocess and native wall measure
different paths through the same runner. Both must run every case. The
native `perform_collect` resets its collection cache per session, and ignore
hooks consult conftest and configuration dynamically. Its persistent cache
tracks state such as last failures and node IDs, not authority to skip
normal collection. Bazel rules_python's `py_test` creates a declared test
executable and carries inherited environment policy; it does not establish
that a host import is safe to memoize across executions.

References: [pytest collection](https://github.com/pytest-dev/pytest/blob/b55ab2aabb68c0ce94c3903139b062d0c2790152/src/_pytest/main.py#L744-L814),
[pytest cache provider](https://github.com/pytest-dev/pytest/blob/b55ab2aabb68c0ce94c3903139b062d0c2790152/src/_pytest/cacheprovider.py#L319-L445),
[rules_python py_test](https://github.com/bazel-contrib/rules_python/blob/d3ea893113375b0c0f788c3315d8a8f488d69af6/python/private/py_test_rule.bzl#L24-L31).
