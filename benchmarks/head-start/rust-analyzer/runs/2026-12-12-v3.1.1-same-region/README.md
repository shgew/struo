# rust-analyzer, published Struo v3.1.1, same-region remote cache (2026-12-12)

Measured on an idle 16-CPU Linux orb (`Linux 6.1.155+`, `AMD EPYC`, 32 GiB RAM) building the `rust-analyzer` binary (`dev` profile) at commit `271bcc0ad9d89541511fbd9288e8a613b53bafc5` with `rustc 1.100.1`.

- **Struo binary**: official published GitHub Release `3.1.1` (`struo-3.1.1-x86_64-unknown-linux-gnu.tar.gz`, source commit `6ec569352c0eb993935d5636613294aeb5b84f06`, SHA-256 `9cae237783f01efc5214409afa021a1d4dfb1f26cc934fea9ef3199eb5c9d4b5`)
- **Other tools**: `cargo 1.100.1`, `sccache 0.21.0`, `bazel 9.3.3` (`rules_rust 0.75.0`), `buck2 2026-07-14-1560aca2`, `subrosa 0.2.0` (`02146cb9`)
- **Remote proxy**: `same-region` (`2 ms` RTT, `5000 Mbit/s`) via [`../../tcp-delay.mjs`](../../tcp-delay.mjs)
- **Correctness**: 181 of 181 completed builds passed binary validation with identical `rust-analyzer parse` output SHA-256 (`86af4a7679ae53b4c6a775c0da7ac973e516991a6bd883273fdf69dea5398f16`), 0 parse failures.

## Results (medians of 5 rounds)

### Cold, remote cache, and second worktree

| Scenario | `cargo` | `cargo-ci` | `sccache` | `bazel` | `buck2` | `subrosa` | `subrosa-ci` | `struo` | `struo-stateful` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `cold` (empty local state) | 36.97s | **31.00s** | 34.02s | 66.56s | 41.47s | 37.85s | 31.77s | 41.85s | 48.88s |
| `remote` (empty local, warm remote) | 36.97s* | 31.00s* | 5.45s (223 MB down) | 4.59s (477 MB down) | 3.14s (85 MB down) | n/a | n/a | **1.18s** (76 MB down) | n/a |
| `remote-leaf` (empty local + leaf edit) | 37.11s | 31.02s | 10.42s (209 MB down) | 15.41s (1004 MB down) | 14.36s (579 MB down) | n/a | n/a | **9.35s** (307 MB down) | n/a |
| `worktree-fresh` (2nd path, local store) | 36.96s | n/a | n/a | n/a | n/a | 34.27s | n/a | **13.27s** | n/a |
| `worktree-leaf` (2nd path + leaf edit) | 37.15s | n/a | n/a | n/a | n/a | 34.29s | n/a | **13.07s** | n/a |

\* Cargo has no built-in remote cache; `remote` ratios compare against Cargo's `cold` (`36.97s`) and `cargo-ci` `cold` (`31.00s`) medians.

### Remote seed cost (unmeasured one-time populate)

| Tool | Seed wall time | Seed upload |
| --- | ---: | ---: |
| `sccache` (Redis) | 34.10s | 223.5 MB |
| `struo` (S3 / `versitygw`) | 46.17s | 383.1 MB |
| `buck2` (`bazel-remote`) | 50.78s | 753.2 MB |
| `bazel` (`bazel-remote`) | 68.26s | 1710.6 MB |

## Caveats and failures

- **Where Struo loses**: On a single-checkout cold build, Struo (`41.85s`) is slower than `cargo-ci` (`31.00s`), `subrosa-ci` (`31.77s`), `sccache` (`34.02s`), `cargo` (`36.97s`), `subrosa` (`37.85s`), and `buck2` (`41.47s`). It beats `bazel` (`66.56s`).
- **Incremental section aborted on `subrosa` core edit 9**: Subrosa's per-edit incremental store reached the orb's free-disk floor (`SR5020: free space in /home/user/bench/work/state/subrosa-store is 2 GiB, below the 2 GiB floor`) during `incremental-core` edit 9, stopping the incremental phase before `struo` and `struo-stateful` ran in this directory. This run directory is kept unmodified; see the companion run [`../2026-12-12-v3.1.1-incremental/`](../2026-12-12-v3.1.1-incremental/) for the complete 5-round incremental comparison across all 7 tools.
- **Why Subrosa is excluded from `remote` and `remote-leaf`**: Subrosa's remote cache requires Landlock ABI 3+ on Linux (unavailable in this orb, `SR5078`) and, per Subrosa's documentation, remote caching shares third-party library crates only rather than workspace binaries, proc macros, or build scripts.
- **Why `worktree-fresh` rebuilds 11 crates in Struo**: `crates/test-utils/src/lib.rs:418` embeds `env!("CARGO_MANIFEST_DIR")`. Because Cargo and Struo pass the absolute checkout path, Struo's dep-info tracking invalidates the 11 downstream crates when the checkout path changes (`864/875` hits, `13.27s`). Subrosa reuses `212/267` third-party units and recompiles all 55 workspace units (`34.27s`). At a fixed CI checkout path (`remote`) with distinct `HOME` and `CARGO_HOME`, Struo hits `875/875` (`1.18s`).
