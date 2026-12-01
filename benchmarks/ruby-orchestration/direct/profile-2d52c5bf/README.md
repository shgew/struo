# Where the two-example RSpec run spends time

The previous [release-build comparison](../1bb006b3/README.md) measured 712.5 ms for full Struo testing with per-example coverage versus 66.5 ms for native dry-run. The following Linux diagnostic uses that same candidate binary (SHA-256 `049da80e3c4870c40602eff0be14e700baed8ddafa49877f70040b0c7c0457de`), Ruby 4.0.10, and RSpec Core 3.13.7. It separates discovery from test execution rather than treating the two commands as equivalent.

Copy the pinned RSpec starter, enable `direct_inventory` and `coverage_per_test`, declare `coverage_sources = ["product.rb"]`, and add a small `product.rb`. Seed `struo test tests --format json` once with `STRUO_CHANGE_TRACKER=off` and `STRUO_CACHE_PROVIDER=local`. For the large discovery case, create one spec registering 10,000 examples whose bodies raise if executed. Time RSpec dry-run with the standard JSON formatter and with the generated `StruoRSpecInventoryFormatter` separately; the latter measures the tool only, not Struo receipt validation, installation, or startup. Check exact ID equality outside the timer.

| Command | Median | Exploratory p95 | Samples |
| --- | ---: | ---: | ---: |
| Full Struo run, two examples | 697.0 ms | 703.8 ms | 20 |
| Native dry-run, two examples | 65.2 ms | 67.5 ms | 20 |
| Direct formatter dry-run, two examples | 65.4 ms | 66.4 ms | 20 |
| Native dry-run, 10,000 examples | 246.7 ms | 253.1 ms | 20 |
| Direct formatter dry-run, 10,000 examples | 240.8 ms | 253.5 ms | 20 |
| `ruby --version` | 2.5 ms | 2.6 ms | 20 |
| `rspec --version` | 54.4 ms | 56.0 ms | 20 |
| `ruby -e 'print RUBY_VERSION'` | 21.6 ms | 22.4 ms | 20 |
| `ruby -e 'print RUBY_PLATFORM'` | 21.6 ms | 22.0 ms | 20 |

A separate [`strace -f -ttt -T -e trace=process` run](process.trace.gz) counted four of each probe, one discovery invocation, and two Ruby adapters each launching one exact example with coverage. The four families of probe medians imply about 400 ms, including about 217 ms from RSpec version checks. The isolated adapter commands took 102.1 and 101.8 ms median (103.5 and 105.1 ms exploratory p95, [20 samples each](coverage-samples.json)). Those diagnostics invoked the materialized adapter directly with one exact ID and the existing coverage hook; the example bodies loaded `product.rb` and each result reported one pass. Subtracting these independently measured components and native discovery from 697 ms leaves about 29 ms. This is not a critical-path measurement or a prediction of a patched run. Do not use traced process durations as untraced timings.

RSpec Core 3.13.7 loads options through [`ConfigurationOptions`](https://github.com/rspec/rspec-core/blob/v3.13.7/lib/rspec/core/configuration_options.rb), where options files can evaluate ERB even for version invocations. Its [`Runner`](https://github.com/rspec/rspec-core/blob/v3.13.7/lib/rspec/core/runner.rb) loads specs and builds the filter-selected groups before reporting; source scanning cannot replace that discovery. [Bazel rules_ruby](https://github.com/bazel-contrib/rules_ruby/blob/9b24a5c2c11b073d1a41b7c209e5572cbf79af49/ruby/private/test.bzl) runs a declared RSpec target through its binary launcher with dependencies and files supplied by Bazel. [Buck2's generic `sh_test`](https://github.com/meta/buck2/blob/fe19b2fabf3e06799c2c68c93d698a45026289ce/prelude/sh_test.bzl) hands a declared executable and its arguments to the test runner. Neither launcher supplies Struo's RSpec inventory or isolated per-example coverage; these are contract comparisons, not timing baselines.

The gap is not formatter time and is not only version probes. Removing or merging probes needs a policy for observing configuration side effects without weakening discovery binding. Dropping the exact coverage processes would change what is measured. The follow-up only improves the framing error and adds escaped-ID and nested-object regression coverage; it does not change the timed success path.
