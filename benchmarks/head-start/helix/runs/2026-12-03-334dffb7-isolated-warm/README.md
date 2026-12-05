# Helix published-main benchmark

Published main does not meet the warm-edit improvement gate. Novel leaf edits take 4.786 s with Struo versus 1.647 s with Cargo, a 2.906 ratio of medians over 20 alternating pairs. No replacement mountain animation was generated.

## Question and scope

Measure the latest published Struo performance changes on the pinned Helix `hx` workload, without importing the archived thread's unpublished optimizations. This is a local release-mode source build of a published main commit, not a downloaded tagged release or a marketing-ready comparison.

Struo is pinned at `334dffb7966b7e74c48cf7041e802863c282f997`. The performance owner confirmed that its settled-graph reuse, result-recency, and receipt fixes are published there and that no changes from that thread await publication. A fetch after measurement still resolves origin/main to this pin. The executable SHA-256 is `5d749c3611ca4f76782e8a6365a7e46cda5bb74f82f89db7c30a7503bd28bf0d`.

The old latest verified candidate measured 2.886 s Struo / 1.869 s Cargo, ratio 1.5441, over 20 cumulative leaf-edit pairs. That candidate included unpublished source changes on `9998e9bf`; it was not a measurement of published main. The new result does not improve that observation or establish native parity. Different orbs and state histories prevent attributing the difference causally to any particular commit.

## Pinned inputs and reproduction

- Helix: `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, default features, only `helix-term`'s `hx` and its dependencies.
- Cargo.lock SHA-256: `53f4bb5a5f653dbaf8ed6fb5223e83e51b659e8fc6120bcba861e29a0aadf29b`.
- Rust/Cargo 1.100.1, Linux x86-64 AMD EPYC orb, 16 visible CPUs and approximately 16 GiB RAM. Affinity 0–7 for both tools, Cargo eight jobs, Struo eight scheduling slots and 6-GiB scheduling budget. This is not an RSS cap. Container ceiling files were unavailable.
- Identical setup disables automatic grammar download/build and sets dev `debug = 0`. Native incremental defaults remain enabled. Struo's equivalent incremental state is explicitly enabled with a 2-GiB maximum in `struo.toml`.
- Clear inherited Cargo profile, incremental, build, target, rustflags and compiler-wrapper overrides. Retain Helix's `--cfg tokio_unstable` and `-C target-feature=-crt-static`. The retained native fingerprint confirms these flags; a Struo compiler process was also inspected with both flags present during the first clean build.
- Fixed XDG/config/cache/log directories and inherited environment within each sequence. No per-sample environment variables, profiling preload, alternate Struo binaries, rendering, or competing builds.
- Local cache provider only. No remote or cloud cache. Dependencies, outputs, action cache, compiler state and filesystem cache stay warm for the warm sequence. No OS page-cache flush.

The initial driver prepares a disposable checkout from `.amp/in/helix-current/prepared`, which must be cloned at the Helix pin with the adapter's `setup()` applied. Its clean population clears Cargo's target/source home and Struo's workspace/cache state before each observation. Both clean timers include required dependency acquisition; source checkout, installed toolchain, setup and building Struo are excluded. Clean results are not compiler-only timings.

```sh
mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 8
mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-334dffb7-published-main/run.py
mv /home/user/helix-benchmark-state/work/target /home/user/helix-benchmark-state/native-isolated
mise exec -- python3 benchmarks/head-start/helix/runs/2026-12-03-334dffb7-isolated-warm/run.py
```

These retained scripts refuse existing destinations. For a fresh reproduction use new result/state destinations throughout. They intentionally retain this run's absolute state paths and exact commands, rather than pretending the warm continuation is independent of its preparation. Copy the retained Helix adapter and setup patch when reproducing preparation.

Corrected native command:

```sh
taskset -c 0-7 cargo build --locked --quiet -p helix-term --bin hx -j 8 \
  --target-dir /home/user/helix-benchmark-state/native-isolated --offline
```

Struo command:

```sh
taskset -c 0-7 /home/user/helix-benchmark-state/struo --cpu-limit 8 --memory-limit 6GiB \
  build cargo_helix_term_bin_hx --quiet
```

## Results

All values are end-to-end seconds. Ratios divide the Struo median by the Cargo median, not a guarantee about every pair. The p95 values are exploratory nearest-rank statistics with 20 samples, not population tail estimates or proof of equivalence.

| Population | n per tool | Cargo median | Struo median | Struo/Cargo | Cargo / Struo exploratory p95 |
| --- | ---: | ---: | ---: | ---: | --- |
| Clean, acquisition included, no remote cache | 3 | 24.964 | 77.306 | 3.097 | Not estimated |
| Corrected warm no-op | 20 | 0.074320 | 0.008968 | 0.121 | 0.085326 / 0.010117 |
| Corrected cumulative novel leaf edit | 20 | 1.647 | 4.786 | 2.906 | 1.707 / 5.220 |
| Leaf source revert | 1 | 1.669 | 4.806 | 2.879 | Not estimated |
| Corrected cumulative novel core edit | 20 | 2.534 | 3.772 | 1.488 | 2.995 / 4.115 |
| Core source revert | 1 | 2.481 | 3.801 | 1.532 | Not estimated |
| Novel semantic version change | 5 | 1.511 | 3.339 | 2.209 | Not estimated |
| Semantic revert | 5 | 1.475 | 2.903 | 1.968 | Not estimated |

Clean Cargo observations: 24.708, 24.964, 25.558 s. Clean Struo observations: 107.789, 71.853, 77.306 s. The slower first observation is retained. The final clean builds seed the first warm sequence. Relocating native outputs then requires a separate excluded prime, 5.420 s Cargo / 3.115 s Struo. These prime costs are neither no-op timings nor fresh-cache restoration timings.

Every leaf/core round appends a new unique comment to the same source file for both tools; tool order alternates. Each tool retains its own state across successive edits. After each 20-pair population, restoring the original source is a separate revert observation. The corrected experiment uses new comment strings so the first experiment's identical source states cannot prewarm its edit actions.

The corrected logs show 20/20 unchanged receipt hits without spawned commands, 20/20 leaf settled-graph reuses with four local commands per build, and 20/20 core settled-graph reuses with two local commands per build. Settled-graph reuse is working; these observations alone do not attribute the remaining elapsed time to a specific subsystem.

A separate follow-up verifies 20/20 receipt hits with every session log captured immediately: Cargo median 0.074819 s / Struo 0.008875 s. This independent no-op population is not pooled with the corrected comparison. Its immediately preceding prime was 0.072526 / 0.008725 s, because the built state was already valid.

## Correctness and retained confounds

The first experiment completes 150 successful timed builds and 75 matching version/help pairs. The corrected experiment completes 146 successful timed builds and 73 matching version/help pairs. Each separately passes five unique semantic version changes and five reverts. The fixture changes the exact `println!("helix {}", VERSION_AND_GIT_HASH)` statement to a unique `helix-probe...` prefix, executes both newly built binaries, verifies the expected prefix and full paired version/help equality, restores the source and verifies `helix ` again. Sources are restored after each experiment.

Independent validation recomputed medians, ranges, nearest-rank p95 and ratios from the raw samples, checked every exit status, rechecked all paired outputs and all semantic prefixes. `evidence-check.json` records the result. These checks do not establish full editor equivalence, byte-identical binaries, or dependency/compiler-option/removed-source correctness. No historical test count is reused as coverage of this pin.

The first warm experiment is retained but superseded for comparison: Cargo wrote its outputs inside the shared checkout. Ten alternating Struo no-ops reported `source change` and reused the settled graph at 3.232–3.907 s; ten reused the receipt at 9.5–10.9 ms. Its mixed 1.622-s median is not normal isolated no-op performance. Moving only native outputs outside the checkout and re-priming eliminates the pattern; all corrected no-ops reuse the receipt. This is a benchmark isolation correction, not a product code change.

Struo's built-in 100-session retention removed 48 of the first experiment's build logs before collection. All raw timings, commands, statuses, stdout/stderr and output comparisons remain; 27 first-experiment build logs and all 73 corrected build logs are retained. The follow-up captures all 21 logs immediately. Its first collector attempt failed after two successful prime builds because a log-pruning record precedes `session started`; that failed attempt and its exact script are retained separately, excluded from all summary populations. The corrected collector selects the session-start record rather than assuming the first line is that record.

## Recovery and animation status

The archived thread's changed-file capture `cap_01a2387f8bdd727c8e39fb2bcc66e28e` recovered 48 files into `.amp/in/helix-recovered/source`. This includes its unverified compact-v4 source experiment and older shared-cache evidence. None of those source changes was applied to the tested build. Its latest warm-evidence archive and mountain-renderer archive could not be transferred because the source thread is archived; a separate file-URL attempt failed too. The historical report remains at https://ampcode.com/artifacts/helix-shared-cache-video-49e7856a-299e-45c6-a1f8-31b19d97b2c3.

No new shared-cache restoration population was measured, and historical local-store restores are not relabeled as cloud-cache or new-pin results. No mountain video, graph substitute, Painter image, release, or social publication was produced. The latest novel-edit comparison remains slower than Cargo and the prior measured candidate. A slightly faster no-op does not justify presenting an improved warm-edit race.

## Evidence

- `meta.json`, `setup.patch`, `struo.toml`, `native-fingerprint.json`: identity, workload and environment.
- `run.py`, `samples.jsonl`, `raw/`, `summary.json`, `validation.json`, `evidence-check.json`: exact corrected runner, all samples/output checks, available sessions, independently checked statistics.
- Sibling `2026-12-03-334dffb7-published-main/`: clean observations, original confounded warm observations, source-build log and retained adapter.
- `noop.py`, `noop-verification2/`, `noop2.log`: verified follow-up. `noop-verification/` and `noop.log` retain the failed collector attempt.

Regenerate a summary from a retained samples file without building anything:

```sh
python3 - <<'PY'
import json, runpy
from pathlib import Path
p = Path('benchmarks/head-start/helix/runs/2026-12-03-334dffb7-isolated-warm/run.py')
namespace = runpy.run_path(str(p))
namespace['SAMPLES'].extend(map(json.loads, p.with_name('samples.jsonl').read_text().splitlines()))
namespace['summarize']()
PY
```

All new files are local and uncommitted on `main`. The tested source pin was already published by its owner; this continuation has not committed or pushed the benchmark evidence or changed product code.
