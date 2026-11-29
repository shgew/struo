# Nx adapter orchestration

This diagnostic compares two Struo binaries and native Nx on the same generated 41-project workspace. It exercises two `nx:run-commands` tasks, an app consuming a library build output, with six declared tasks per project. This is a synthetic direct-command workload, not a plugin-executor, test-suite, or native Nx performance claim across workspaces.

The fixture uses Node 26.10.0, npm 11.19.1, and Nx 22.6.5 with a checked-in npm lockfile. Each variant gets an independent checkout, dependencies, local cache and runtime data. Installs and seeds are outside the reported timings. Each round replaces the library's input with the same new value in each checkout, times the builds in rotating order, then times no-ops in reverse order. The harness checks the bytes of both outputs and the expected cache status after each invocation. Both watchers are disabled, so results describe daemonless local execution, not warmed developer daemons. Nearest-rank p95 is exploratory; raw samples include all losses and outliers.

```sh
mise exec -- python3 benchmarks/nx-orchestration/run.py \
  --baseline /absolute/path/to/struo-before \
  --candidate /absolute/path/to/struo-after \
  --native --pairs 20 --trace --output /tmp/struo-nx-results
```

Use an idle host. `--trace` retains processes from an extra semantic edit, not a timing sample. `samples.json` retains each timed invocation; `raw/` holds command output, Struo sessions and optional process traces. `meta.json` records binary SHA-256 values, versions and environment controls.

## First round, 2026-11-29

20 matched rounds on a 16-CPU Linux orb, using Rust 1.99.0 release builds. The baseline is Struo `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`; the candidate has only the workspace output-list hoist in product code. Builds use local caches. Restore work is not timed separately.

| Mode | No-op median / exploratory p95 | Semantic edit median / exploratory p95 |
| --- | ---: | ---: |
| Struo baseline | 0.631 / 0.665 s | 0.679 / 0.707 s |
| Struo candidate | 0.628 / 0.659 s | 0.672 / 0.696 s |
| Native Nx | 0.313 / 0.331 s | 0.329 / 0.348 s |

All 120 timed builds, three seeds, and three traced edits checked both output files and both task cache outcomes. The candidate lost 7 of 20 no-op pairs and 9 of 20 edit pairs to the baseline. The small median improvements do not show practical parity: native Nx was faster in every measured pair in both scenarios. This wall-clock benchmark does not isolate the resolver or measure peak resources.

The [raw samples](results/samples.json), [summary](results/summary.json), [binary provenance and settings](results/meta.json), and [raw archive](results/raw.tar.gz) retain the complete run. The archive contains 216 files and was verified against the original files with `tar --compare`. SHA-256: `e6b2f2ba0649133467092754a4e3d160f5ba2dee7c352d72f0382ba3b2344e9f`.

## Reference behavior

- Nx 22.6.5's [`run-one`](https://github.com/nrwl/nx/blob/22.6.5/packages/nx/src/command-line/run/run-one.ts) requests the project graph. [`createProjectGraphAsync`](https://github.com/nrwl/nx/blob/22.6.5/packages/nx/src/project-graph/project-graph.ts) selects the daemon or computes through the installed plugins and validates workspace files. Reusing its graph snapshot without these checks is not equivalent. Both observed daemonless modes started Nx plugin workers.
- Nx's [`task-hasher`](https://github.com/nrwl/nx/blob/22.6.5/packages/nx/src/hasher/task-hasher.ts) distinguishes task order from dependency output inputs. The app explicitly declares `dependentTasksOutputFiles`. A smoke run with `dependsOn` alone showed the app was incorrectly a benchmark cache hit after the library changed, while the library itself rebuilt. The harness rejects stale output in either variant.
- Nx's [`task-orchestrator`](https://github.com/nrwl/nx/blob/22.6.5/packages/nx/src/tasks-runner/task-orchestrator.ts) looks up successful results by task hash and restores declared outputs; the daemon can attest that existing outputs are already current. [Bazel rules_js `js_run_binary`](https://github.com/aspect-build/rules_js/blob/f5f3e319f89b29ebd7bf542d607efe77316cc515/js/private/js_run_binary.bzl) instead composes explicit source inputs, tool/runfiles, working directory and file/tree outputs into a build action. It does not discover an arbitrary Nx project or infer plugin inputs. The Nx adapter continues to treat discovery and scheduled execution separately.
