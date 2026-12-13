# ripgrep multi-worktree benchmark (Cargo vs Subrosa vs Struo)

Measures local multi-worktree workflows on [`BurntSushi/ripgrep`](https://github.com/BurntSushi/ripgrep) (`14.1.1`, commit `4649aa9700619f94cf9c66876e9549d83420e16c`), building the `rg` binary (`dev` profile) across Cargo, Subrosa, and Struo.

## Scenarios

Every scenario starts from clean fresh checkout copies at distinct filesystem paths and validates every produced `rg` binary by checking `rg --version` and verifying identical SHA-256 search output on `crates/core`.

1. **`cold`**: single fresh checkout, empty local build cache (`cargo`, `cargo-ci`, `subrosa`, `subrosa-ci`, `struo`).
2. **`worktree-2nd`**: second fresh checkout at a different path sharing the local cache after a warm build of worktree 1 (`cargo`, `subrosa`, `struo`).
3. **`worktree-2nd-leaf`**: third fresh checkout at a different path with a fresh uncached edit in `crates/core/main.rs` (`cargo`, `subrosa`, `struo`).
4. **`worktree-5x-cold`**: 5 concurrent fresh checkouts started simultaneously from an empty shared local store (`cargo`, `subrosa`, `struo`). Directly tests concurrent cold deduplication and peak memory footprint across parallel worktrees.
5. **`worktree-5x-warm-leaf`**: 5 concurrent fresh checkouts, each with its own unique uncached edit in `crates/core/main.rs`, after a warm build of `main` has populated the shared local store (`cargo`, `subrosa`, `struo`). Models 5 parallel agents branching off `main`.

## Metrics

- **Wall time** (`duration_s`): monotonic elapsed time for the full batch to complete.
- **CPU time** (`cpu_total_s`): combined user + system CPU time across all child processes (`RUSAGE_CHILDREN` delta).
- **Peak RSS** (`peak_rss_mb`): maximum summed `VmRSS` across the spawned process trees sampled every 25 ms from `/proc`.

## Reproduce

Requires `rustc` and `cargo` 1.100.1, `sr` (Subrosa 0.2.0), and `struo` (3.1.1), plus a pre-fetched `ripgrep 14.1.1` checkout (`cargo fetch --locked`) and a fetched-only Subrosa store containing only `fetches-v1`, `index-v1`, and `src-v1`.

```sh
STRUO_SOURCE_REVISION=6ec569352c0eb993935d5636613294aeb5b84f06 \
STRUO_BUILD_ORIGIN="GitHub release 3.1.1 (struo-x86_64-unknown-linux-gnu.tar.gz)" \
python3 benchmarks/head-start/ripgrep-worktrees/run.py \
  benchmarks/head-start/ripgrep-worktrees/runs/<run-id> \
  --struo /absolute/path/to/struo --rounds 5 --concurrency 5
```
