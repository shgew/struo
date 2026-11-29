# Ruby orchestration diagnostics

This is a local Struo development comparison, not a release benchmark or a
Head Start project. Both executables are Linux debug builds from the same
Struo baseline and Rust toolchain. The before source is the pushed
`1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`; apply the retained Ruby patch
to that revision to reconstruct the after product source. Both builds run
the same Ruby installation and gems. See `results/meta.json` for exact
versions and binary checksums.

## Method

- The small RSpec and Minitest workspaces come from the pinned Struo starters.
  A seed runs each through the respective Struo CLI and checks that both units
  passed. Each variant and runner has its own workspace; each variant has its
  own XDG cache and state. The change tracker is off, and caching is local.
- The plan cases time warm explicit plan export through the full CLI. We check
  batch and target equivalence. We retain rather than equate the binding
  fingerprints, since the changed prelude participates in the fingerprint.
  Native RSpec and Minitest do not export Struo plans.
- The inventory case times the materialized adapter directly with a generated
  10,000-example suite and the real RSpec dry-run. Each example body raises if
  executed. We compare every sorted unit ID to the expected IDs. The direct
  native control runs the same RSpec dry-run and JSON formatter but does not
  pay Struo startup, JSON normalization or inventory writing. Comparing its
  example IDs happens outside the timer.
- Each scenario has 20 before/after pairs, alternating order, with the native
  control rotating through positions in the inventory scenario. No compilation
  runs during timing. Seeds are untimed for comparison purposes. The p95 is
  nearest rank and exploratory, not an equivalence claim. GNU time reports the
  largest RSS of the command or its children, not their combined memory.

To reproduce with the same Ruby and gems installed, build both binaries
using `mise exec -- cargo build --locked -p struo-cli --bin struo`, then run:

```sh
mise exec -- python3 benchmarks/ruby-orchestration/run.py /path/to/before /path/to/after /path/to/new-results
```

## Results

Seconds, median / exploratory p95; 20 observations per cell:

| Scenario | Before | After | Native |
| --- | ---: | ---: | ---: |
| RSpec dry-run and inventory | 0.465 / 0.566 | **0.415 / 0.515** | 0.390 / 0.415 |
| RSpec plan export | 4.548 / 4.826 | 4.522 / 4.876 | Not applicable |
| Minitest plan export | 4.324 / 4.623 | 4.297 / 4.525 | Not applicable |

Inventory median decreased 10.8%, but the adapter still took 6.4% longer
than bare RSpec at the median, and about 24% longer at p95. The adapter
produces an additional normalized inventory; the native control writes only
RSpec JSON. No native parity is established. RSpec plan p95 regressed 1.0%,
and the small plan median differences do not establish a meaningful speedup.
Median maximum RSS for inventory was 64,100 KiB before, 65,948 KiB after and
64,044 KiB native; this probe does not establish lower overall memory usage.

`results/samples.json` keeps all 140 timings in measured order.
`results/raw.tar.gz` contains every command's stdout, stderr and RSS, both
first-round inventories and all four seed test reports. The archive was
extracted and compared byte-for-byte with the raw directory. The two retained
baseline `strace` profiles are separate from the timed runs. They show two
invocations of each relevant version probe during full plan export. Within one
lowering, the host already memoized identical probes; deduplicating the Starlark
calls does not eliminate subprocesses across analysis sessions.

## Native source references

- RSpec Core 3.13.7's `exe/rspec` invokes `RSpec::Core::Runner`. Its `runner.rb`
  configures the runner, loads spec files and announces filters before
  dispatching ordered example groups through the reporter. Keeping the native
  dry-run preserves configuration, load-time behavior and example identity.
  A source-only file scan cannot replace it.
- Minitest 6.0.0's `lib/minitest.rb` installs an `at_exit` handler which runs
  the registered suites with that process's `ARGV`. Loading several test files
  into one interpreter changes process isolation and can change results, so
  Struo still runs one interpreter per selected file.
- Bazel's [`rb_test`](https://github.com/bazel-contrib/rules_ruby/blob/81a3c0abd2da6dd7ca8bc5c676aa138ea4ea4955/ruby/private/test.bzl)
  uses the `rb_binary_impl` rule and
  [execs the declared entrypoint](https://github.com/bazel-contrib/rules_ruby/blob/81a3c0abd2da6dd7ca8bc5c676aa138ea4ea4955/ruby/private/binary/binary.sh.tpl#L100)
  through the configured toolchain (and Bundler when declared). It does not
  reinterpret RSpec or Minitest semantics. The public Buck2 prelude does not
  list a Ruby rule family for comparison.
