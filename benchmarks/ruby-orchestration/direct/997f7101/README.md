# RSpec direct inventory release-build comparison

This unpublished diagnostic measures the full `struo test tests --format json` command on two RSpec examples with isolated per-example coverage. The native arm is a discovery-only reference: `rspec spec --dry-run --format RSpec::Core::Formatters::JsonFormatter --out native.json`. It does not execute examples, collect coverage, or write Struo results.

The baseline is `997f710197de00b09fe2e7d8715df0d31c5e6c9a`; the candidate is that revision plus [the retained patch](candidate.patch.gz). Build both with `mise exec -- cargo build --release --locked -p struo-cli --bin struo -j 6`. See [metadata](meta.json) for binary hashes and tool versions. The Linux AMD EPYC orb exposed 16 CPUs and about 7.8 GiB of memory; Struo used its default memory budget and an independent local cache per arm. No builds ran during measurement.

```sh
mise exec -- python3 -B benchmarks/ruby-orchestration/direct.py \
  /path/to/before /path/to/after /path/to/new-results \
  --base 997f710197de00b09fe2e7d8715df0d31c5e6c9a \
  --candidate 997f7101-plus-retained-patch --rounds 20
```

Each arm starts with its own pinned starter, with both specs adjusted to call the same instrumented Ruby method. The candidate is also run with the compact adapter to isolate the opt-in from changes in the binary. After one untimed seed, the two release binaries alternate order and the two controls rotate through positions. The harness deletes prior checked outputs and observations outside the timer. It checks identical IDs in all arms and checks two passing results with both scopes covering `product.rb` for every Struo arm.

| Arm | Median | Exploratory p95 | Samples |
| --- | ---: | ---: | ---: |
| Pinned Struo, compact adapter | 743.4 ms | 753.9 ms | 20 |
| Candidate Struo, compact adapter | 743.8 ms | 749.6 ms | 20 |
| Candidate Struo, direct inventory | 714.2 ms | 719.4 ms | 20 |
| Native RSpec, discovery only | 66.6 ms | 71.1 ms | 20 |

The median per-round time ratio was 0.961 against the pinned release build and 0.958 against the same-binary control. Direct inventory was faster than both adapter arms in all 20 rounds. Native discovery was much faster, but it does less work. This does not establish native parity or performance on large projects; nearest-rank p95 is exploratory.

[Samples in execution order](samples.json), [summary](summary.json), and [raw stdout, stderr, RSS and checked reports](raw.tar.gz) are retained, including the untimed seed outputs. The archive was compared against all 399 raw files. The accompanying ShellSpec logs retain the failed pinned baseline, the first draft's failure under the stronger control, and the final four passing examples. They are not part of the timed rounds.
