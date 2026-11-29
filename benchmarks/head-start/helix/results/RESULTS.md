# Helix: Head Start results

struo 2.33.0 against cargo 1.99.0 (5f94df478 2026-08-27), measured 2026-11-28 on Linux x86_64, 16 CPUs, 8 GiB.
Build origin: Unpublished Linux release CI artifact, GitHub Actions run 46075910899. Source revision: `d60d86f9b32b8663c81ba9e0dc943dcdc5c5baa7`. Binary SHA-256: `591d98e027b7ea3e5c6e1e238f633d7ee587daa9e8cb9a770e4de323cc5a35cc`.
Helix at [`1a3fdfda6dfd`](https://github.com/helix-editor/helix/commit/1a3fdfda6dfdda4567af6093a6249bb2bb422fc6) (2026-11-20), building `cargo_helix_term_bin_hx` with `cargo build --locked --quiet -p helix-term --bin hx`.
Median of 3 runs. Disables Helix's tree-sitter grammar download (HELIX_DISABLE_AUTO_GRAMMAR_BUILD) and sets debug = 0 in the dev profile, which Struo applies only when a profile names it. Both tools use the Rust toolchain mise selects for this repository.
Shared cache restored to the seed snapshot before each measured Struo build; copies and server startup are outside the timer.

## Build time

| Scenario | cargo | Struo, loopback | Struo, rtt-10ms | Struo, rtt-50ms | Struo, rtt-150ms | Struo, same-region | Struo, office | Struo, home |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Fresh checkout | 18.0 s | 1.3 s | 3.1 s | 10.8 s | 30.0 s | 1.7 s | 5.1 s | 9.5 s |
| Fresh checkout, `helix-term` edited | 18.9 s | 8.5 s | 11.4 s | 23.0 s | 53.3 s | 9.2 s | 15.1 s | 26.9 s |
| Fresh checkout, `helix-core` edited | 18.2 s | 10.6 s | 13.1 s | 22.7 s | 47.8 s | 10.9 s | 16.6 s | 28.4 s |
| Fresh checkout, no shared cache |  | 17.7 s |  |  |  |  |  |  |
| Built checkout, `helix-term` edited | 1.6 s | 7.2 s |  |  |  |  |  |  |
| Built checkout, `helix-core` edited | 2.9 s | 10.2 s |  |  |  |  |  |  |

## Network profiles and cache traffic

Per fresh-checkout Struo build. Request latency runs from the request reaching the proxy to the last byte of its response.

| Scenario | Profile | Round trip | Bandwidth | Requests | Connections | p50 | p95 | p99 | Down | Up |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Fresh checkout | loopback | 0 ms | unlimited | 1224 | 8 | 0.26 ms | 0.92 ms | 8.6 ms | 19.6 MiB | 0 MiB |
| Fresh checkout | rtt-10ms | 10 ms | unlimited | 1226 | 8 | 10.57 ms | 11.31 ms | 12.29 ms | 19.6 MiB | 0 MiB |
| Fresh checkout | rtt-50ms | 50 ms | unlimited | 1226 | 8 | 50.65 ms | 51.47 ms | 52.06 ms | 19.6 MiB | 0 MiB |
| Fresh checkout | rtt-150ms | 150 ms | unlimited | 1226 | 8 | 150.96 ms | 151.72 ms | 152.34 ms | 19.6 MiB | 0 MiB |
| Fresh checkout | same-region | 2 ms | 5000 Mbit/s | 1225 | 8 | 2.67 ms | 4.22 ms | 15.83 ms | 19.6 MiB | 0 MiB |
| Fresh checkout | office | 20 ms | 1000 Mbit/s | 1226 | 8 | 20.75 ms | 21.53 ms | 33.43 ms | 19.6 MiB | 0 MiB |
| Fresh checkout | home | 40 ms | 200 Mbit/s | 1226 | 8 | 40.71 ms | 41.6 ms | 42.56 ms | 19.6 MiB | 0 MiB |
| Fresh checkout, `helix-term` edited | loopback | 0 ms | unlimited | 1584 | 8 | 0.36 ms | 26.72 ms | 61.29 ms | 106.3 MiB | 111.6 MiB |
| Fresh checkout, `helix-term` edited | rtt-10ms | 10 ms | unlimited | 1586 | 11 | 10.68 ms | 31.75 ms | 65.62 ms | 106.3 MiB | 111.6 MiB |
| Fresh checkout, `helix-term` edited | rtt-50ms | 50 ms | unlimited | 1586 | 11 | 51.04 ms | 61.65 ms | 100.18 ms | 106.3 MiB | 111.6 MiB |
| Fresh checkout, `helix-term` edited | rtt-150ms | 150 ms | unlimited | 1586 | 14 | 151.03 ms | 157.7 ms | 220.61 ms | 106.3 MiB | 111.6 MiB |
| Fresh checkout, `helix-term` edited | same-region | 2 ms | 5000 Mbit/s | 1586 | 8 | 2.68 ms | 30.43 ms | 72.84 ms | 106.3 MiB | 111.6 MiB |
| Fresh checkout, `helix-term` edited | office | 20 ms | 1000 Mbit/s | 1586 | 11 | 20.7 ms | 41.93 ms | 73.89 ms | 106.3 MiB | 111.6 MiB |
| Fresh checkout, `helix-term` edited | home | 40 ms | 200 Mbit/s | 1586 | 11 | 40.88 ms | 106.29 ms | 358.07 ms | 106.3 MiB | 111.6 MiB |
| Fresh checkout, `helix-core` edited | loopback | 0 ms | unlimited | 1625 | 8 | 0.34 ms | 24.15 ms | 55.07 ms | 92.2 MiB | 170.3 MiB |
| Fresh checkout, `helix-core` edited | rtt-10ms | 10 ms | unlimited | 1628 | 8 | 10.72 ms | 30.65 ms | 57.88 ms | 92.2 MiB | 170.3 MiB |
| Fresh checkout, `helix-core` edited | rtt-50ms | 50 ms | unlimited | 1628 | 10 | 50.88 ms | 60.47 ms | 98.17 ms | 92.2 MiB | 170.3 MiB |
| Fresh checkout, `helix-core` edited | rtt-150ms | 150 ms | unlimited | 1628 | 10 | 151.02 ms | 158.69 ms | 190.47 ms | 92.2 MiB | 170.3 MiB |
| Fresh checkout, `helix-core` edited | same-region | 2 ms | 5000 Mbit/s | 1628 | 8 | 2.72 ms | 22.52 ms | 52.62 ms | 92.2 MiB | 170.3 MiB |
| Fresh checkout, `helix-core` edited | office | 20 ms | 1000 Mbit/s | 1628 | 10 | 20.78 ms | 41.5 ms | 95.7 ms | 92.2 MiB | 170.3 MiB |
| Fresh checkout, `helix-core` edited | home | 40 ms | 200 Mbit/s | 1628 | 10 | 40.87 ms | 94.99 ms | 383.95 ms | 92.2 MiB | 170.3 MiB |

## Commit history

The last 500 commits on the first-parent line (2026-03-14 to 2026-11-20), mapped onto the 232-target graph of `cargo_helix_term_bin_hx`:

- 55% change no file of any target in the graph, so a shared cache restores the whole build.
- The median commit invalidates 0 targets and the 90th percentile 8, counting every dependent.
- 7.6% touch Helix's dependency manifests, which can also change external packages; that is not counted above.

| Target | Commits changing it | Commits invalidating it |
| --- | --- | --- |
| `cargo_helix_term_bin_hx` | 129 | 225 |
| `cargo_helix_term` | 129 | 225 |
| `cargo_helix_core` | 54 | 66 |
| `cargo_helix_view` | 53 | 134 |
| `cargo_helix_lsp` | 14 | 78 |
| `cargo_helix_loader` | 13 | 16 |
| `cargo_helix_tui` | 13 | 145 |
| `cargo_helix_dap` | 10 | 77 |
| `cargo_helix_lsp_types` | 5 | 8 |
| `cargo_helix_stdx` | 4 | 4 |
| `cargo_helix_event` | 4 | 4 |
| `cargo_helix_vcs` | 4 | 72 |
| `cargo_helix_dap_types` | 3 | 3 |
| `cargo_helix_parsec` | 0 | 0 |
