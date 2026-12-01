# Rejected CMake SONAME query batch

The candidate replaces two discovery queries per versioned library with one fresh Ninja query for all symlink outputs. This reduces subprocesses on ordinary graphs but is **not safe to ship**. The command output can exceed the existing 16 MiB capture cap before discovery has a chance to fall back to individual queries. The cap must stay in place.

The focused ShellSpec stages two libraries with identical output basenames and versions in different directories, including a path with a space. It expects the SONAME to stay with its own library and counts the path arguments per Ninja query. The [baseline test](red.log.gz) correctly stages both libraries but queries one path at a time. The [candidate test](green.log.gz) stages both and queries all four paths together. The test passing does not cover the capture edge case.

The adversarial review also found that passing a real path ending in `^` back to Ninja has special lookup semantics. The recorded candidate defers to the old path for this suffix and for input paths that the old parser would trim; the output-size blocker remains.

## Paired release result

Both optimized Linux x86-64 executables were built at `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d` with `CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 mise exec -- cargo build --release -p struo-cli -j 5`. Only the second has the [candidate patch](candidate.patch.gz). The [pinned zlib 1.3.1 discovered workload](../../README.md) builds `zlib` and `zlibstatic` with CMake 4.5.0, Ninja 1.13.2, and GCC 13.3.0. Struo also discovers the graph, maps compiler paths, and stages its shared library. The edit and revert checks load the shared library, not the static archive.

Median / exploratory nearest-rank p95 in milliseconds, 24 observations per cell:

| Scenario | Baseline | Rejected candidate | Native | Candidate faster than baseline |
| --- | ---: | ---: | ---: | ---: |
| No-op | 382.94 / 396.09 | 369.35 / 374.81 | 2.76 / 2.98 | 22 / 24 |
| Warm edit | 431.76 / 440.88 | 417.56 / 427.38 | 33.30 / 34.59 | 23 / 24 |

The candidate reduced the two medians by 3.5% and 3.3%, respectively, but native remained faster in every round. Separate no-op [traces](traces.tar.gz) confirm two Ninja query subprocesses before and one after. [Raw records](samples.json) include all 144 timed observations and six seed/revert checks with binary hashes, exact edit hashes, command lines, logs, and verified `zlibVersion()` results. Counts, values, medians, and p95s were verified from the raw records. Trace timings, seeds, and reverts are excluded from the table.

## Reproduce the capture blocker

In a scratch directory with Ninja 1.13.2, create 32 versioned library edges and 700 readers with long paths. Only 64 short paths go into the batch. The batch produced 22,064,920 bytes; the individual development link produced 689,457 bytes, and the individual real library produced 50 bytes. The batch exceeds the cap; both old queries fit individually.

```sh
python3 - <<'PY'
from pathlib import Path

links = [f"lib{i}.so" for i in range(32)]
with Path("build.ninja").open("w") as f:
    f.write("rule CMAKE_SYMLINK_LIBRARY\n  command = true\nrule LINK\n  command = true\n")
    for link in links:
        f.write(f"build {link} {link}.1: CMAKE_SYMLINK_LIBRARY {link}.1.2\n")
    for i in range(700):
        f.write(f"build {('x' * 120 + '/') * 8}consumer_{i}: LINK {' '.join(links)}\n")
PY
ninja -t query $(ninja -t targets rule CMAKE_SYMLINK_LIBRARY) | wc -c
ninja -t query lib0.so | wc -c
ninja -t query lib0.so.1.2 | wc -c
```
