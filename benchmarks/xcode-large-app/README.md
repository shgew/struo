# Synthetic large iOS workspace

Measure cold and incremental Debug builds of the same generated iOS simulator workspace with `xcodebuild` and plain `struo build`. This is a local-state comparison following the [Head Start evidence protocol](../head-start/README.md), not a shared-cache experiment. The workspace has no external dependencies and needs no Struo configuration.

## Workload

| Tier | Swift frameworks | Purpose |
| --- | ---: | --- |
| `smoke` | 10 | Check the toolchain and products |
| `medium` | 100 | Shorter modular workload |
| `large` | 300 | Large modular workload |
| `extra-large` | 600 | Larger scaling check |

Each framework has eight Swift files. Frameworks share a shallow dependency graph, and the app links and embeds them. The app also compiles Objective-C, copies a text resource, compiles an asset catalog, and embeds two app extensions. Every tenth framework has a resource. Both timed build commands select the app, its dependencies and a standalone XCTest bundle. The generator writes a project, workspace and shared scheme from scratch; no project-generation tool or network access is needed.

The project requests the native architecture and iOS simulator SDK, unoptimized Swift, ad hoc signing and DWARF debug information. The harness checks product architecture and platform, but does not audit effective compiler flags or object debug information. Matching project settings alone does not establish equivalent compiler work. The project disables Xcode's separate debug dylib and compilation cache for this workload; it leaves normal incremental compilation enabled. The harness uses the selected Xcode (or `DEVELOPER_DIR`) for both tools. It isolates the workspaces, Struo's home and Xcode's DerivedData, and does not change host defaults or contact a shared cache.

## Run

With Python 3.11+, full Xcode and its iOS simulator SDK, run the comparison on an idle Mac. From the repository root:

```sh
python3 -B benchmarks/xcode-large-app/compare.py /absolute/path/to/new-results \
  --struo-binary /absolute/path/to/struo \
  --struo-revision FULL_STRUO_COMMIT \
  --struo-origin 'release asset URL or exact local build command' \
  --tier large --pairs 3
```

Start with `--tier smoke --pairs 1` to validate the setup, not to draw timing conclusions. Every invocation requires a new results directory and uses disposable build directories. Run behind an exclusive job queue if sharing the host.

To inspect or build the project independently:

```sh
python3 -B benchmarks/xcode-large-app/generate.py /tmp/generated-ios --tier smoke
cd /tmp/generated-ios
xcodebuild -workspace BenchmarkApp.xcworkspace -scheme BenchmarkApp \
  -configuration Debug -destination 'generic/platform=iOS Simulator' build
struo build
```

## Timing and checks

1. Time one build per tool from empty build directories and no reusable local action cache. The toolchains are already installed; macOS's filesystem caches are not flushed.
2. Prime both tools with one untimed build. For warm pairs, keep each tool's outputs, build database and compiler state in its own workspace at the same path. Use the `Build description path` line from the cold Xcode build to identify its cache entry, then check before and after each warm invocation that it is still the only on-disk build description; check any newly logged path against it. The harness records build service PIDs before and after each invocation but does not require the service process to persist; the baseline is **xcodebuild, primed DerivedData**, not a long-lived Xcode IDE session.
3. Alternate which tool goes first in each pair. A **no-op** changes nothing. A **leaf edit** changes one Swift file in the app, and a **core edit** changes one Swift file in the shared base framework. Apply the same body edit to both tools before timing; the edits form successive warm sequences, not repeated builds from independently restored seeds. After both sequences, revert the edits and build both tools outside the timed sample set.
4. After each cold build, check the app's embedded frameworks and extensions, simulator architecture and SDK for representative executables and the unit-test bundle, resources, and linked Objective-C class. After every build, including the revert, check the exact edited markers in the app executable and embedded base framework. These are build artifact checks, not simulator execution, test execution or byte-for-byte product equivalence.

Results include command and toolchain provenance in `meta.json`, ordered observations and exact edit revisions in `samples.jsonl`, validation in `validation.jsonl`, and stdout/stderr under `raw/`. `summary.json` retains per-tool medians and ranges and the median of paired Struo/Xcode ratios, which is not the ratio of medians. `compare.py NEW_RESULTS --summarize` regenerates `summary.json` and `RESULTS.md` from a complete, validated run, including both untimed priming and revert builds. Treat a single cold pair as context and the warm sample counts as descriptive. They do not establish p95, statistical equivalence or performance on another project.

## Reference run

The [600-framework run](runs/2026-12-03-4d143382-600/RESULTS.md) used the official Struo 2.59.2 release and Xcode 27.2 (27B52) on an Apple M4 Max running macOS 27.2.1. Both tools produced the checked app and test bundles. Xcode used the same cached build description for all warm samples; no Xcode build service process was observed persisting across invocations. The retained `raw.tar.gz` normalizes host home and temporary paths and redacts the simulator entitlement's signing-team prefix.

| Scenario | Pairs | xcodebuild median (s) | Struo median (s) |
| --- | ---: | ---: | ---: |
| Cold | 1 | 52.960 | 139.856 |
| No-op | 3 | 7.147 | 18.855 |
| One-file app edit | 3 | 8.341 | 20.655 |
| One-file shared framework edit | 3 | 8.400 | 39.483 |

Struo took longer in all three no-op pairs and all three app-edit pairs at this tier. On each no-op, Struo reported 605 cached targets and the Xcode log showed no Swift or Objective-C compilation. The data shows end-to-end wall time, not which work accounts for the gap.

The retained run does not establish compiler-flag or DWARF equivalence between the two tools. Its timings remain observations of these commands, not an equivalent-compiler-work approval or a measurement of current Struo.

The retained runner checksum identifies the script used for measurement. The current summarizer additionally rejects truncated evidence missing an untimed build; this does not change the recorded timings.
