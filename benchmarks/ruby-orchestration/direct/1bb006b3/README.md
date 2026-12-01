# Final RSpec direct inventory diagnostic

The [first release-build experiment](../997f7101/README.md) describes the workload and method. This rerun adds the final receipt framing check, which rejects nested JSON before decoding. The candidate is `1bb006b3d09176b90eac26ccf99a2f550810d715` plus [the retained patch](candidate.patch.gz). The older pinned adapter benchmark remains a reference; the same-binary adapter isolates the opt-in on the final binary. This is an unpublished release-build comparison, not a released-version benchmark.

Build and run as in the first experiment, replacing the candidate binary and passing `--candidate 1bb006b3d09176b90eac26ccf99a2f550810d715-plus-retained-patch`. Keep `--base 997f710197de00b09fe2e7d8715df0d31c5e6c9a` for the baseline binary source and fixture pin. See [metadata](meta.json) for checksums and tool versions.

| Arm | Median | Exploratory p95 | Samples |
| --- | ---: | ---: | ---: |
| Pinned Struo, compact adapter | 741.8 ms | 751.5 ms | 20 |
| Final Struo, compact adapter | 742.3 ms | 749.3 ms | 20 |
| Final Struo, direct inventory | 712.5 ms | 723.5 ms | 20 |
| Native RSpec, discovery only | 66.5 ms | 67.7 ms | 20 |

Direct inventory was faster than both adapter arms in all 20 rounds. Median paired ratios were 0.959 versus the older pin and 0.961 versus the same-binary adapter. Native dry-run was much faster and did not execute tests or measure coverage. These numbers do not establish native parity or large-suite performance.

The [targeted ShellSpec log](rspec-final-green.log.gz) covers current-working-directory-sensitive registration, declared input changes, report permissions, failed discovery, duplicate IDs, malformed nested JSON, formatter overflow, and existing RSpec and Minitest controls. The [samples](samples.json), [summary](summary.json) and [399 raw files](raw.tar.gz) retain all arms and the untimed seed. The archive was compared byte-for-byte with the original raw directory.
