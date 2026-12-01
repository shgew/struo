# Bazel no-op timing and rejected experiments

These measurements use the release binary and bridge from the [combined-analysis comparison](CONFIGURED-OUTPUTS.md), pinned Bazel 9.3.3, and the same Tuist macOS 26.6.2 arm64 guest (8 vCPUs, 8 GiB). The fixture is a local module with one copy action. These are historical measurements, not measurements of the revision that publishes this report.

## Where the no-op spends time

Seven uninstrumented warm runs took 1.397 s median. Seven instrumented runs took 1.464 s median. All outputs matched. The uninstrumented run broke down as follows:

| Wall-clock interval | Median |
| --- | ---: |
| Session start to first native launch, including graph selection and staging | 34 ms |
| Confined workspace `query` action | 580 ms |
| Between native operations, including extraction and graph expansion | 31 ms |
| Confined `aquery` action | 704 ms |
| After `aquery` through session end, including lowering and the owned action | 35 ms |

The diagnostic wrapper measured about 1.16 s in the two Java subprocesses. Bazel's command traces covered about 508 ms, including 37 ms for query evaluation and 75 ms for the configured analysis phase. The remaining 644 ms includes JVM and bridge startup, initialization before the command trace, and teardown; it is not a direct measurement of startup alone. Fourteen distinct Java PIDs and output bases confirmed that Struo starts two fresh processes per build. Native Bazel reused one server PID and took 43 ms median.

The pre-spawn part of confinement setup took about 2 ms across both actions. The diagnostic did not separate OS sandbox launch from Python startup after spawn. Archive and receipt capture took about 21 ms; extraction and copies took 46 ms. These medians describe overlapping or nested measurements and should not be added to the table.

## Candidates not adopted

Each row covers 20 paired release builds per arm, excluding the seeds. Values are median / exploratory nearest-rank p95. Each experiment validated all 123 outputs, including its seeds.

| Candidate and scenario | Native Bazel | Struo baseline | Candidate | Candidate losses vs baseline |
| --- | ---: | ---: | ---: | ---: |
| Direct result forwarding, no-op | 0.048 / 0.061 s | 1.491 / 1.619 s | 1.517 / 1.602 s | 4/20 |
| Direct result forwarding, edit | 0.055 / 0.064 s | 1.539 / 1.739 s | 1.535 / 1.623 s | 10/20 |
| Serial GC, no-op | 0.046 / 0.055 s | 1.392 / 1.409 s | 1.402 / 1.440 s | 14/20 |
| Serial GC, edit | 0.053 / 0.059 s | 1.456 / 1.500 s | 1.469 / 1.521 s | 14/20 |

Direct result forwarding removed the duplicate `aquery` result-tree copy. The paired median difference was −7.8 ms for no-op and +0.1 ms for edit, while the overall no-op median increased. The result did not justify adding a separate lowering path. Serial GC increased both paired medians (+13.2 ms and +16.6 ms). It also failed to launch on the pinned JDK when `JAVA_TOOL_OPTIONS=-XX:+UseG1GC` was supplied; the baseline launched with the same environment. Neither experiment changed query freshness, confinement, or scheduling policy. Neither candidate shipped.

[Raw evidence](noop-phases-evidence.tar.gz) contains the profile wrapper and runner, build and session logs, Java traces, process receipts, both paired sample sets, the combined release harness, the two candidate changes, and the collector-conflict log. Each paired archive records tool hashes, commands and fixture inputs. Query caching remains disabled.
