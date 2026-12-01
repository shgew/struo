# Bazel artifact path reuse

Struo resolves an artifact path lazily and reuses it only within the same fresh `aquery` response. The existing artifact index holds the resolved paths. Dependency traversal, host commands, execution admission, input checks, and persistent cache keys are unchanged.

## Parser replay

The fixture uses Bazel 8.4.2 to produce a JSON action graph for 256 genrules with 256 shared source files. Twenty alternating parser replays use the exact same response. The test first compares the full lowered action lists, then times Starlark program parsing and evaluation, including JSON decode but excluding Bazel and action execution. Both variants use the debug frontend built from baseline `04f309f4836a599325cc924bf2b306d97687a413`. Tail estimates use the nearest rank and are exploratory.

| Parser | Median | Exploratory p95 | Maximum |
| --- | ---: | ---: | ---: |
| Before | 5.398 s | 5.831 s | 5.970 s |
| After | 1.318 s | 1.413 s | 1.610 s |

This is a 75.6% reduction in median replay time for this high-reuse graph. It is not an optimized release-build result or evidence of faster native analysis. Graphs with little path reuse amortize less of the tuple and index update cost.

## Paired public builds

Each arm used an independent live workspace, cache, and warm Bazel server. A single genrule copies a source line to a declared output. The harness rotates tool order and checks exact output bytes and matching source hashes. There were 20 observations per cell and 123 successful builds including seeds. Struo uses debug binaries built with debug symbols disabled and the default change tracker enabled (`off` is not a recognized override). Native Bazel is pinned to 8.4.2. The fixture is intentionally too small to stress shared artifact-path decoding.

| Scenario | Native median / p95 | Before median / p95 | After median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.067 / 0.161 s | 0.500 / 0.885 s | 0.466 / 1.010 s |
| Semantic edit | 0.097 / 0.176 s | 1.895 / 2.720 s | 1.992 / 2.645 s |

The candidate lost on no-op p95 and edit median versus the unchanged Struo executable, and both Struo variants lost to native in every reported cell. This does not establish an end-to-end improvement or native parity. The bundled raw evidence contains all samples and the superseded experiment that also shared dependency-set visits. That part was removed after review found that it could mask an existing recursion-depth diagnostic.

## Optimized public builds after shared prelude reuse

The release candidate combines response-local artifact path reuse with skipping the execution-root probe when there is no runfiles manifest to rewrite. Both optimized binaries were built with `CARGO_BUILD_JOBS=4 mise exec -- cargo build --locked --release -p struo-cli --bin struo` against base `5452b869e25d2c044d6decf466908031d3797c8e`. Native Bazel was again 8.4.2. The same rotating harness checked 123 successful builds including seeds, with 20 observations per cell.

| Scenario | Native median / p95 | Release baseline median / p95 | Release candidate median / p95 |
| --- | ---: | ---: | ---: |
| No-op | 0.032 / 0.037 s | 0.141 / 0.158 s | 0.119 / 0.137 s |
| Semantic edit | 0.037 / 0.049 s | 0.300 / 0.322 s | 0.277 / 0.295 s |

The combined candidate reduced the release baseline medians by 15.9% and 7.6%, respectively. The comparison does not isolate the two changes. Native wins in both cases. The release evidence also retains the earlier unpaired-in-time baseline runs, which cannot isolate the shared baseline changes. The probe regression failed on the old route and passed on the candidate; all 13 Bazel native-project Shellspec examples passed on the paired candidate binary, including a runfiles manifest that still needs the probe.

## Evidence and reproduction

`evidence.tar.gz` contains the replay JSON, fixture generator, scratch test body, paired harness, exact fixture and pins, binary checksums, CLI/session logs, source hashes, and all timings. Extract it into `.amp/in/bazel` from the repository root. Run `python3 .amp/in/bazel/pair.py <new-results-dir-name> <before-struo> <bazel-8.4.2> 20 <after-struo>` with freshly built binaries. To repeat the isolated parser replay, add the retained scratch body as a temporary `#[test]` in the frontend prelude integration suite, then run `CARGO_PROFILE_DEV_DEBUG=0 mise exec -- cargo test -p struo-frontend --test prelude bazel_aquery_parser_profile_scratch -- --nocapture`. It reads the archived response and baseline source; the candidate comes from the checkout.

`release-evidence.tar.gz` contains the optimized comparison, source patches, provenance, correctness checks, and both earlier release baseline runs.

## Native reference

The Bazel 8.4.2 source is pinned at [`93cde47`](https://github.com/bazelbuild/bazel/commit/93cde47ab3236b3b7124b41824f843f3659064de). Its [aquery](https://github.com/bazelbuild/bazel/blob/93cde47ab3236b3b7124b41824f843f3659064de/src/main/java/com/google/devtools/build/lib/runtime/commands/AqueryCommand.java#L140-L170) and [cquery](https://github.com/bazelbuild/bazel/blob/93cde47ab3236b3b7124b41824f843f3659064de/src/main/java/com/google/devtools/build/lib/runtime/commands/CqueryCommand.java#L174-L190) build and process separate requests. The native [action cache checker](https://github.com/bazelbuild/bazel/blob/93cde47ab3236b3b7124b41824f843f3659064de/src/main/java/com/google/devtools/build/lib/actions/ActionCacheChecker.java#L600-L653) checks artifacts, action keys, and environment. The Struo change performs less work decoding a single response. It does not infer what native analysis can skip, cache responses between requests, or use an old response in place of a fresh check.
