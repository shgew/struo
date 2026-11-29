# Scoped test metadata on pytest

This synthetic Linux benchmark measures the generic scoped Starlark metadata
engine on pytest. The measured change does not modify the Python prelude or
change cache keys. It compares two optimized source builds, not distributed
release binaries. The native command runs all declared tests in every cell;
it has no equivalent of a Struo action-cache hit or report restoration.

## Reproduce

Build the parent `18261442fa80f2ae72afb5cdef30d2f4140302b7` and its direct
child `ec5e235e216f28c7ef9fe4c8167b99abdc2e15b1` in a detached checkout.
The measured harness comes from `203bb505ea0c394a6620692d34754ccf456c628a`.
Copy each executable to a separate path before building the next one.

```sh
CARGO_PROFILE_RELEASE_STRIP=debuginfo taskset -c 0-7 mise exec -- \
    cargo build --locked --release -p struo-cli --bin struo -j 4
```

Install Python 3.12.3 and the package versions in `meta.json`. Run one
30-file smoke pair first, then run the main comparison into a new directory:

```sh
taskset -c 0-7 python benchmarks/pytest-orchestration/run.py BEFORE AFTER NEW_RESULTS \
    --base-revision 18261442fa80f2ae72afb5cdef30d2f4140302b7 \
    --candidate-revision ec5e235e216f28c7ef9fe4c8167b99abdc2e15b1 \
    --build-profile 'release (thin LTO, codegen-units=1, strip=debuginfo)' \
    --wide-files 2500 --pairs 20 --upgrade-cache hit --require-bound-manifest
```

Each arm starts with an independent checkout and home. The harness rotates
execution order and times warm edits, unchanged calls, and calls after report
deletion. Struo uses a local cache, a 512 MiB limit, and no change tracker.
The smoke pairs and the instrumented adapter profiles are not in the timed
population. No local build or separate profiling command ran alongside the
measured trials.

## Results

Seconds, median / exploratory nearest-rank p95, with 20 observations per arm
per cell. The paired reduction is one minus the median of after/before ratios.

| Scenario | Struo before | Struo after | Native pytest rerun | Paired reduction | After slower pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| 3 files, edit | 0.578 / 0.609 | 0.353 / 0.369 | 0.074 / 0.081 | 38.9% | 0/20 |
| 3 files, hit | 0.498 / 0.557 | 0.274 / 0.292 | 0.074 / 0.081 | 45.0% | 0/20 |
| 3 files, restore | 0.503 / 0.529 | 0.278 / 0.286 | 0.074 / 0.077 | 44.8% | 0/20 |
| 2,500 files, edit | 4.504 / 4.700 | 4.241 / 4.481 | 3.754 / 3.927 | 5.8% | 1/20 |
| 2,500 files, hit | 1.766 / 1.874 | 1.496 / 1.652 | 3.781 / 3.993 | 14.7% | 0/20 |
| 2,500 files, restore | 1.762 / 1.904 | 1.503 / 1.630 | 3.783 / 3.899 | 14.5% | 0/20 |

Wide edits still took about 487 ms longer than native by median. Native also
remained faster in all three small cells. The only regression against the
Struo parent was wide edit pair 2. Wide hits and restores were faster than a
native rerun in all 20 pairs, not faster than an equivalent native cache operation.
The median measured wide pytest action moved from 2.744 s to 2.732 s, much
less than the whole-command difference. This run does not time individual
Struo orchestration stages or establish performance on other projects.

## Correctness and evidence

All 360 timed commands and six untimed seeds passed. The two instrumented
collection inventories were byte-identical. Every timed Struo call published
a newly bound pytest manifest with the exact current case IDs and file
sharding. Edited suites ran pytest once; hits and restores ran it zero times
and matched all three output hashes from that round's miss. Reusing the old
cache with the new binary preserved the outputs, and editing declared config
forced a miss.

The after binary also passed 13 focused Shellspec examples covering portable
batch rejection and replay, mutation during execution, and deferred coverage:

```sh
STRUO_CHANGE_TRACKER=0 STRUO_BIN=/absolute/path/to/after mise exec -- shellspec \
    --fail-no-examples spec/test_capability_spec.sh:804:822:851:863:886:930:943:961:974:1002:1033:1053:1066
```

`meta.json` pins both binary hashes and the harness hash. `samples.jsonl`
contains each timing, `summary.json` contains the calculations, and
`raw.tar.gz` contains the logs, outputs, manifests, profiles and untimed
controls. `smoke.tar.gz` is separate. Both archives were compared to the
original files.
