# Helix warm-build starting point

This profile predates the shared local execution state changes. It is a
diagnostic, not a paired before/after measurement or a parity result.

- Struo: `1ebb59e1a8509fe82a8d579e8994cb0722eec5d3`, built with
  `mise exec -- cargo build --locked --profile bootstrap --bin struo -j 4`.
  Binary SHA-256: `646418c061c52cee0bd3ee9bb73e0f931afae17d5b69ff3df0b4fa94007c5e64`.
- Helix: `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`; both checkouts used the
  Head Start Helix setup (disable grammar downloads and set dev `debug = 0`).
- Linux x86_64 (6.1.155+), 16 logical CPUs, 7,963 MiB RAM. Rustc 1.99.0
  (`b940084d7`), Cargo 1.99.0 (`5f94df478`). Local cache only, no network
  shaping, and change tracker left at the Struo default.

All wall times are seconds. The suites ran sequentially, Struo first, with
independent live checkouts. Each suite seeds once, then alternates an unedited
build with an accumulating comment edit in `helix-term/src/commands.rs`.
Comments were `// Rust warm-build control N` for N = 1 through 3, preceded
and followed by a newline. Seeds are not a comparable cold benchmark.

| Case | Struo samples | Struo median / exploratory p95 | Cargo samples | Cargo median / exploratory p95 |
| --- | --- | --- | --- | --- |
| Seed (excluded from warm statistics) | 18.880 | | 18.953 | |
| No-op | 0.059 / 0.058 / 0.058 | 0.058 / 0.059 | 0.077 / 0.082 / 0.077 | 0.077 / 0.082 |
| Leaf comment edit | 6.135 / 5.966 / 6.076 | 6.076 / 6.135 | 1.682 / 1.669 / 1.621 | 1.669 / 1.682 |

The exploratory p95 uses nearest rank and is only the maximum of these three
samples. Both executables report `helix 25.07.1 (1a3fdfda)`. Cargo honors the
workspace's `--cfg tokio_unstable` and `-C target-feature=-crt-static`; this
Struo revision does not. Cargo retains native incremental state; this Struo
revision does not have the managed-state integration. The edit is not semantic.

Struo's three untraced edits spent 4.949/4.848/4.939 s in library rustc and
0.483/0.465/0.488 s in binary rustc. Library archive capture took
0.135/0.127/0.134 s and executable capture took 0.162/0.165/0.166 s.
These are stage durations, not additive critical-path measurements. All three
no-op logs had no action command completions. A separate `strace -f -qq -e
trace=execve` no-op showed the Rustup proxy invoking rustc `--print sysroot`,
direct rustc `--version --verbose` and `--print cfg`, and `getconf
GNU_LIBC_VERSION`. The extra traced leaf build also ran both crate build
scripts and both rustc compiles. Traced wall times are excluded from the table.

With warmed pages, 20 standalone subprocess samples per probe (rotating
order) give these median / nearest-rank p95 costs in milliseconds: sysroot
6.352/7.446, version 3.318/4.194, cfg 3.972/4.582, libc 0.676/0.821.
These are not the savings a probe cache would deliver. Removing all four
process launches could not close the observed warm-leaf gap by itself.

## Reproduce

Run under the repository's `mise exec` environment so both tools use Rust
1.99.0. Prepare two checkouts of the pinned Helix revision and run the Helix
project setup in each. Use independent XDG config, cache and state directories
for Struo and `STRUO_CACHE_PROVIDER=local`. Clear profile-related environment
overrides via the Helix project's `isolate_env`; retain Cargo's default native
incremental compilation. Fetch Cargo dependencies before seeding. Use the
same command for the seed, each no-op and each leaf build, and record Bash
`time` wall time with `TIMEFORMAT='%R %U %S'`:

```sh
struo -C "$struo_checkout" build cargo_helix_term_bin_hx --quiet
cargo build --locked --quiet -p helix-term --bin hx
```

Run the Cargo command from its own checkout. Inspect Struo session logs to
distinguish action command time from asset capture. Use a separate run for
process tracing so trace overhead stays out of the samples.

## Reference implementations inspected

- [Cargo at the Rust 1.99.0 revision](https://github.com/rust-lang/cargo/blob/5f94df4789f005f9a352888e8355ffc645b7ed0e/src/compiler/mod.rs#L1920-L1930)
  passes `-C incremental` with a unit-specific directory. Its [filesystem
  freshness check](https://github.com/rust-lang/cargo/blob/5f94df4789f005f9a352888e8355ffc645b7ed0e/src/compiler/fingerprint/mod.rs#L1246-L1335)
  compares output/dependency mtimes and uses only `.rmeta` where the edge
  does not require object code. Struo must not replace content verification
  with this timestamp policy.
- [rules_rust](https://github.com/bazelbuild/rules_rust/blob/5d40f133884051b9a823937884ec62aac3abfe79/rust/private/rustc.bzl#L1910-L1929)
  keeps full and metadata command lines compatible but gives the two actions
  separately owned output paths. Its [metadata action](https://github.com/bazelbuild/rules_rust/blob/5d40f133884051b9a823937884ec62aac3abfe79/rust/private/rustc.bzl#L2089-L2120)
  is independently schedulable. This is not evidence that running rustc
  twice would help Helix's leaf binary, which requires linked objects.
- [Buck2](https://github.com/facebook/buck2/blob/0f967e6b3c0086d8fcfc9a7da2589bc4380d2428/prelude/rust/build.bzl#L2253-L2314)
  retains incremental outputs locally and explicitly disables shared cache
  uploads for those actions because rustc's incremental artifacts need not
  be byte-identical. Its retained state and cache policy are separate from
  metadata pipelining.
