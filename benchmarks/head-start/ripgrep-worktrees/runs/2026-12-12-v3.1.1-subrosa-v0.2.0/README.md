# ripgrep 14.1.1 multi-worktree run: Struo v3.1.1 vs Subrosa v0.2.0 vs Cargo (2026-12-13)

Measured on an idle 16-CPU Linux orb (`Linux 6.1.155+`, `x86_64`) building `BurntSushi/ripgrep` `14.1.1` (`4649aa9700619f94cf9c66876e9549d83420e16c`, `rg` binary, `dev` profile) with `rustc 1.100.1`.

- **Struo**: official GitHub Release `3.1.1` (`6ec569352c0eb993935d5636613294aeb5b84f06`)
- **Subrosa**: official GitHub Release `0.2.0` (`02146cb950750e4c58e775708b0b5304ec02d020`)
- **Cargo**: `1.100.1` (`3acc79c0c`)
- **Correctness**: every produced `rg` binary across all 5 rounds and all worktrees returned `ripgrep 14.1.1 (rev 4649aa9700)` and identical search output SHA-256 on `crates/core`.

## Results (medians of 5 rounds)

### Single worktree and sequential second worktree

| Scenario | Tool | Wall | CPU | Peak RSS | Units built / cached |
| --- | --- | ---: | ---: | ---: | ---: |
| `cold` (1 worktree) | `cargo-ci` | **3.25s** | 13.2s | 1,475 MB | n/a |
| `cold` (1 worktree) | `cargo` | 3.64s | 14.9s | 1,455 MB | n/a |
| `cold` (1 worktree) | `subrosa` | 3.72s | 15.2s | 1,449 MB | 45 / 0 |
| `cold` (1 worktree) | `subrosa-ci` | 3.77s | 15.0s | 1,476 MB | 45 / 0 |
| `cold` (1 worktree) | `struo` | 4.13s | 15.3s | 1,452 MB | 129 / 20 |
| `worktree-2nd` (unchanged) | `struo` | **0.27s** | **0.38s** | **115 MB** | 0 / 149 |
| `worktree-2nd` (unchanged) | `subrosa` | 1.19s | 2.42s | 390 MB | 8 / 37 |
| `worktree-2nd` (unchanged) | `cargo` | 3.58s | 14.4s | 1,469 MB | n/a |
| `worktree-2nd-leaf` (edit `main.rs`) | `struo` | **1.17s** | **2.35s** | 563 MB | 2 / 147 |
| `worktree-2nd-leaf` (edit `main.rs`) | `subrosa` | 1.19s | 2.38s | **379 MB** | 8 / 37 |
| `worktree-2nd-leaf` (edit `main.rs`) | `cargo` | 3.59s | 14.4s | 1,463 MB | n/a |

### Five concurrent worktrees

| Scenario | Tool | Wall | CPU | Peak RSS | Total units built / cached |
| --- | --- | ---: | ---: | ---: | ---: |
| `worktree-5x-cold` (empty store) | `subrosa` | **4.51s** | **27.4s** | **1,854 MB** | 77 / 148 |
| `worktree-5x-cold` (empty store) | `cargo` | 6.97s | 91.0s | 7,229 MB | n/a |
| `worktree-5x-cold` (empty store) | `struo` | 7.61s | 89.8s | 7,749 MB | 579 / 166 |
| `worktree-5x-warm-leaf` (5 unique edits, warm store) | `struo` | **1.62s** | **14.0s** | 2,449 MB | 10 / 735 |
| `worktree-5x-warm-leaf` (5 unique edits, warm store) | `subrosa` | 2.02s | 14.3s | **1,740 MB** | 40 / 185 |
| `worktree-5x-warm-leaf` (5 unique edits, warm store) | `cargo` | 6.93s | 91.0s | 7,238 MB | n/a |

## Honest takeaways

- **Where Subrosa wins**: On 5 concurrent cold checkouts against an empty store (`worktree-5x-cold`), Subrosa's cross-process admission daemon deduplicates in-flight third-party compilations, cutting wall time to `4.51s` (vs Cargo `6.97s` and Struo `7.61s`), CPU to `27.4s` (3.3x less than Cargo and Struo), and peak RSS to `1,854 MB` (3.9x less than Cargo and 4.2x less than Struo). Struo currently has no local cross-process single-flight daemon, so 5 simultaneous cold invocations race on uncached crates. Subrosa also uses less peak RSS on warm concurrent leaf builds (`1,740 MB` vs Struo `2,449 MB`) and finishes a single cold build faster (`3.72s` vs `4.13s`).
- **Where Struo wins**: Once the local store has a warm build of `main`, Struo caches workspace crates as well as third-party dependencies. On an unchanged second worktree (`worktree-2nd`), Struo finishes in `0.27s` with `0` crates compiled (`4.4x` faster than Subrosa's `1.19s`, `13.2x` faster than Cargo's `3.58s`). On 5 concurrent worktrees each making a unique leaf edit (`worktree-5x-warm-leaf`), Struo finishes in `1.62s` wall time (only 2 actions built per worktree vs Subrosa's 8 workspace units per worktree in `2.02s`, and `4.3x` faster than Cargo's `6.93s`).
