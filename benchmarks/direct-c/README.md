# Direct C/C++ archive reuse

This measures a mixed `c_library`: the 15 production C translation units
from zlib 1.3.1 and its C++ iostream adapter, pinned to
`51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf`. The candidate opts in to
`deterministic_archive`. The baseline and candidate use the same Struo
bootstrap profile, C/C++ flags, compilers and GNU archiver. A plain Ninja
1.13.2 graph compiles the same sources with the same flags and creates the
same archive, including member order. It uses ordinary timestamp-based
edges, not content-aware compile wrappers. This is a Linux local-cache
experiment, not a comparison against a separately tuned Ninja graph.

## Results

20 alternating/rotating rounds per scenario, one successful observation per
mode in each round. Values are milliseconds, median / exploratory nearest-rank
p95. Seeds, executable checks, and separate process traces are excluded.

| Scenario | Baseline Struo | Opt-in Struo | Ninja |
| --- | ---: | ---: | ---: |
| No change | 5.61 / 6.04 | 5.65 / 6.28 | 0.90 / 1.07 |
| C++ comment edit | 255.89 / 266.65 | 249.45 / 258.15 | 200.25 / 213.09 |
| C semantic edit | 217.86 / 227.74 | 218.69 / 233.71 | 26.32 / 27.34 |

The candidate ran `ar` on none of the 20 C++ comment edits, versus every
one on the baseline and Ninja. All three compiled exactly one unit. The
archive and adapter object stayed byte-identical. The 2.5% lower Struo
median is specific to that lane; the other two lanes did not improve. All
three candidate medians and p95s are slower than Ninja's. Twenty rounds
are not sufficient to claim parity or statistical equivalence. The mixed
graph still needs both compilers, so this does not time compiler probe
elimination. A separate cold C++-only process trace shows that the candidate
does not launch `cc --version` and still compiles and archives the object.

Every timed build is followed by an untimed link and executable probe. The
probe round-trips C++ stream data through zlib and checks the expected C
`zError` return value, including after same-length semantic edits. It writes
outside the watched workspace so it does not invalidate the no-op receipt.
The harness also checks the corresponding source hashes and identical
archive hashes across modes, and requires the expected compilation and
archive counts for every sample. The three modes keep separate live
workspaces, homes and caches. `ar crs` passed a determinism preflight with
identical object bytes and different mtimes.

## Source reference

- [zlib's native Makefile](https://github.com/madler/zlib/blob/51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf/Makefile.in) identifies the C units in its static library. The experiment adds the pinned iostream adapter to exercise direct C++ compilation too.
- [Ninja's output dirtiness implementation](https://github.com/ninja-build/ninja/blob/3441b633c2fe2c494e958780ba0f4227b1327634/src/graph.cc#L278-L354) checks missing outputs, input mtimes, and the recorded command hash. Its [restat path](https://github.com/ninja-build/ninja/blob/3441b633c2fe2c494e958780ba0f4227b1327634/src/build.cc#L918-L947) can prune later work when a command leaves an output mtime unchanged.
- [Buck2's C++ archive rule](https://github.com/facebook/buck2/blob/0f967e6b3c0086d8fcfc9a7da2589bc4380d2428/prelude/cxx/archive.bzl#L78-L114) uses explicit object arguments and handles determinism differently across archivers. Struo's corresponding reuse is opt-in, so a wrapper, platform tool, or user-selected archiver is not inferred to have that contract.

## Reproduce

Build the two Struo revisions with `mise exec -- cargo build --locked --profile
bootstrap -p struo-cli` and keep separate binary paths. The measured candidate
is the recorded baseline plus `results/candidate.patch.gz`. From a fresh
output directory, run:

```sh
git clone https://github.com/madler/zlib /tmp/struo-zlib
git -C /tmp/struo-zlib checkout 51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf
python3 benchmarks/direct-c/paired.py \
  --upstream /tmp/struo-zlib --before /path/to/baseline --before-rev BASE_SHA \
  --after /path/to/candidate --after-rev CANDIDATE_SHA \
  --ninja /path/to/ninja --tracker --pairs 20 --profile --out /tmp/struo-c-results
```

See [binary and tool provenance](results/meta.json), [all timed samples](results/samples.json),
and the [summary](results/summary.json). `results/raw.tar.gz` contains all timed
stdout, stderr, wall times and Struo session logs, plus seeds, standalone
process traces and the earlier trial results (which used superseded
policies). `results/verification.tar.gz` contains the regression evidence.
