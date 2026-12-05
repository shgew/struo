# Compact cached graphs improve warm edits, with a remaining leaf loss

The compact-cache candidate reconstructs the same seed and settled graphs from
96.46% and 42.96% fewer stored bytes. Warm edit results improve against both
baseline brackets, including their native controls. Leaf builds still lose all
20 Cargo pairs. These are unpublished local release builds, not current-main,
cold-build, shared-cache restoration or memory-consumption results.

## Question and pinned inputs

Measure deduplication of repeated deferred expansions and ordered
definition-dependency lists in derived and settled graph caches. The settled
key hashes the compact representation through a buffered writer. Existing
observation/freshness checks and full settled-graph validation remain. Size and
allocation checks reject invalid or excessive references. Old formats miss and
rebuild; no public target-kind or action-digest contract changes.

- Struo base: `87c02a0c5ad04f8149206ea615d43a37ea9a4826`, plus the respective
  retained patches. Local `main`, uncommitted and unpushed.
- Fetched `origin/main`: `84a103c1ff759da0286acd2c833385c28bd6c52f`. This experiment
  deliberately compares the prior pinned local executable with its compact-cache
  successor, rather than claiming to measure that newer published revision.
- Baseline SHA-256: `f63ee8f021e3e7557bbca6b2316215e6867ffbc18e60c0b074c8e2941d73258d`.
- Candidate SHA-256: `ba80f76b988e673dfd10bd4084e8bbe0c360746810787299896b109ef23f7b08`.
- Helix: `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, `hx`, dev debug=0,
  automatic grammars disabled, Rust/Cargo 1.100.1. Keep native incremental
  defaults. Both tools use the same prepared checkout and toolchain settings.
- Affinity 0–7, eight jobs/slots, Struo scheduling budget 6 GiB, enabled local
  execution state capped at 2 GiB. Independent native/Struo compiler/output
  states, prefetched dependencies and unflushed OS cache. Local cache only.
- No competing build, render or profiler during timing. The release build and
  tests finish first; their disposable tmpfs target is removed before capture.

`pins.json` records 22 source hashes and both complete source-patch hashes.
`source.patch` includes the new untracked Rust files. `baseline.patch` identifies
the previous complete-input-list executable. The earlier unpublished changes
remain in both; this experiment does not claim they shipped.

Candidate build command:

```sh
CARGO_TARGET_DIR=/dev/shm/struo-compact-target mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 2
```

`original-driver.py` and `run.py` retain exact commands, environment sanitization,
source edits, alternating tool order and artifact checks. Each phase has one
excluded prime, 20 pairs each unchanged/cumulative novel leaf/core, one leaf and
core revert pair, and five semantic-change/revert pairs. Phases run in order
before, candidate, after. They are sequential brackets, not randomized
candidate/baseline pairs. The three `meta.json` files retain host, memory,
compiler versions, setup patch and cache conditions.

## Results

Medians in seconds, n=20 per tool and cell:

| Scenario | Cargo before | Struo before | Cargo candidate | Struo candidate | Cargo after | Struo after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Unchanged | 0.085084 | 0.010106 | 0.079366 | 0.009402 | 0.085276 | 0.010295 |
| Novel leaf edits | 2.012164 | 2.918470 | 1.567717 | 2.183656 | 1.654173 | 2.554857 |
| Novel core edits | 2.622417 | 1.769286 | 2.553267 | 1.529933 | 2.505972 | 1.670156 |

Candidate Struo wins 20/20 unchanged and core pairs and 0/20 leaf pairs. Leaf
ratio of medians is 1.392889; median paired ratio is 1.408456. Core ratio of
medians is 0.599206. Ratios of medians are not medians of paired ratios.

Leaf raw candidate time is 25.18%/14.53% below the before/after baselines, while
its Cargo controls are 22.09%/5.23% faster. Candidate Struo/Cargo ratios improve
3.97%/9.82%. Core ratios improve 11.19%/10.09%. No-op ratios improve 0.26%/1.88%
while bypassing this patch. The native drift prevents attributing the entire
raw decrease to the optimization or estimating a precise causal speedup.

Candidate exploratory nearest-rank build p95, n=20: unchanged Cargo 0.084191 s,
Struo 0.009646 s; leaf Cargo 1.648156 s, Struo 2.333669 s; core Cargo 3.218742 s,
Struo 1.641217 s. These are exploratory build percentiles, not production-tail
or cache-request percentiles. Each phase's `summary.json` also retains n,
minimum, maximum, p95 and both ratio methods for every main cell.

All 120 main edit observations across the three phases reuse both graphs,
expand zero rounds, and execute four leaf or two core commands. All 60 no-ops
reuse their receipts with no commands. No repeated expansion explains this
remaining leaf loss.

### Acquisition, primes and extra controls

Medians in seconds; prime and source reverts n=1/tool, semantic controls
n=5/tool in each phase:

| Population | Cargo before | Struo before | Cargo candidate | Struo candidate | Cargo after | Struo after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Excluded prime | 2.948764 | 1.056249 | 2.479520 | 7.501283 | 1.551797 | 4.303537 |
| Leaf source revert | 2.085125 | 3.186435 | 1.702783 | 2.277733 | 1.660925 | 2.545286 |
| Core source revert | 2.185405 | 1.554705 | 2.598243 | 1.669439 | 2.587213 | 1.660254 |
| Semantic change | 1.617810 | 1.467201 | 1.814969 | 1.357742 | 1.681211 | 1.479328 |
| Semantic revert | 1.677824 | 0.950716 | 1.820827 | 0.841041 | 1.741260 | 0.982500 |

The candidate prime expands 21 rounds without spawning commands; the old formats
and executable identity no longer authorize reuse. Baseline-before reuses both
graphs; baseline-after prime reports no reuse or expansion. All remain retained
without being folded into the warm edit/no-op cells. Original dependency
acquisition and seed-state creation were not repeated. Semantic controls after
the interruption support correctness, not an uninterrupted performance claim.

## Graph size and elapsed boundaries

| Cache | Baseline bytes | Candidate bytes | Reduction | Targets |
| --- | ---: | ---: | ---: | ---: |
| Derived seed | 19,493,707 | 690,191 | 96.46% | 109 |
| Settled snapshot | 11,380,775 | 6,491,586 | 42.96% | 826 |

All three measured inventories have identical canonical reconstructed graph
digests. The extra post-benchmark `graph-proof.py --capture` probe retains
compressed baseline/candidate cache contents and reproduces those hashes
offline. It also checks candidate version/help against the final native
control. Its 4.417323-second successful invocation is separate from the 438
timed builds and is excluded from their statistics. Disk sizes do not establish
peak-memory savings.

Unprofiled leaf elapsed medians, n=20; these intervals include other work and
are not isolated function timers or CPU attribution:

| Interval | Before | Candidate | After |
| --- | ---: | ---: | ---: |
| Session start through derived reuse | 189.759 ms | 89.482 ms | 173.553 ms |
| Derived through settled reuse | 222.708 ms | 134.353 ms | 211.801 ms |
| Session start through settled reuse | 411.819 ms | 224.748 ms | 387.470 ms |
| Session start through first command | 785.286 ms | 508.064 ms | 716.807 ms |
| Outside union of command intervals | 1,068.130 ms | 731.197 ms | 967.416 ms |

Independent medians need not sum. `comparison.json` retains all individual
boundaries and bracket calculations. No new CPU profile was collected.

## Correctness, failures and limitations

- Fresh final-source release graph-analysis tests: 292 passed, zero failed,
  seven ignored. `verification/analysis-final.log` retains the command result.
- Replay integration: 56 passed, one failed. The low-memory handoff test expects
  rejection but the command succeeds and runs both actions. The same fixture
  succeeds with both pinned previous and candidate executables, with matching
  `ranran` markers. `verification/handoff-control.json` pins those binaries.
  This failure predates this cache patch; leave its test and unrelated memory
  admission code unchanged. Both original and final failed suite logs remain.
- Strict release CLI Clippy, formatting and diff checks pass. The evidence retains
  the initial Clippy style failure, its automatic fix and the pre-fix source patch.
- The three benchmark populations complete 438 successful builds and 219
  matching version/help pairs, including 15 semantic changes and 15 reverts.
  All 219 Struo session logs survive. Binary/source pins remain unchanged,
  and Helix sources are restored.
- The disk guard stops candidate extra controls after 136 successful builds,
  after all main timings finish. The original log, sample prefix and partial
  summary remain. An archive preserves the inactive historical restoration store;
  `tar -d` verifies its contents before only the ten missing controls finish.
  `disk-continuation.json` records its checksum and restoration command. Active
  cache/compiler/output paths stay unchanged. No main observation is repeated;
  no failure or outlier is discarded. Baseline-after runs after this relocation.
- No full workspace, ShellSpec, all-target Clippy, macOS, full-editor,
  complete compiler-command-equivalence, dependency/option/removed-source or
  peak-memory result is claimed. No root Tuist configuration exists.
- Results support warm local improvement while retaining a 39.29% leaf loss
  by ratio of medians. They establish neither native parity nor cold/cloud-cache
  performance. Nothing was committed, pushed, merged or rendered.

Executed product checks, with `CARGO_TARGET_DIR=/dev/shm/struo-compact-target`
set for the Rust commands:

```sh
mise exec -- cargo test --locked --release -p struo-cli --bin struo commands::graph::analysis:: -j 2
mise exec -- cargo test --locked --release -p struo-cli --test deferred_graph -j 2 -- --test-threads=4
mise exec -- cargo clippy --locked --release -p struo-cli --bin struo -j 2 -- -D warnings
mise exec -- cargo fmt --all -- --check
git diff --check
```

## Evidence and offline reproduction

`pins.json`, the two source patches, phase metadata/setup patches and exact
harnesses identify the inputs. Each phase retains raw observations, stdout,
stderr, edits, output checks, gzipped session logs, summary and graph inventory.
`graph-proof/` retains the additional cache-content comparison.

After extraction, these commands require Python but not the fixture or binaries:

```sh
for phase in before candidate after; do python3 check.py "$phase"; done
python3 graph-proof.py
python3 compare.py
python3 verify.py
sha256sum -c SHA256SUMS
```

To collect new measurements, prepare the pinned checkout and independent warm
states described by the retained driver; build/pin the executables, select a
new results directory and run through mise. `run.py` refuses to overwrite an
existing population. `finish.py` only resumes this exact recorded interruption.
