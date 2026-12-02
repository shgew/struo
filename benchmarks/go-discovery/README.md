# Go package-loading comparison

Run this against a disposable checkout with a complete `go.sum` and Go on PATH:

```sh
mise exec -- python3 benchmarks/go-discovery/run.py /tmp/project
```

The script acquires sources and uses native Go to establish a fixed module map
before timing. It compiles the owned scanner before timing too. Each measured
invocation loads package files, constraints, imports, embeds and test imports.
It checks the complete nonstandard package closure and selected module versions
against native `go list -deps -test -json ./...`, including source lists and cgo
flags. It discards synthetic native test packages and standard-library records.
The owned scanner terminates traversal at standard-library imports.

First invocation means a fresh subprocess, not cold filesystem caches. Native
listing starts with a fresh Go build cache. Repeated invocations reuse that
cache. Both paths run after oracle setup has touched the project files. The
owned timing sums one scanner invocation per first-party package; native lists
the module in one invocation. The script excludes Struo engine initialization,
MVS, metadata/source acquisition, deferred scheduling, sandbox setup and helper
compilation. Do not report these numbers as end-to-end graph loading speedups.

## Recorded project

`tidwall/gjson` revision `eac321fcfa0d566563f1bd173c91fffbc6c48ec2`, Go 1.27.3,
Linux amd64, cgo disabled. Its complete nonstandard closure contains GJSON,
`tidwall/match` v1.1.1 and `tidwall/pretty` v1.3.0. The evidence archive records
the selected file/import/settings projection and each sample. Native and Struo
test execution each passed 107 tests; Struo also reported three skipped
benchmarks. Struo discovered this project from its native go.mod with no authored
targets, while a Go-command guard rejected native graph commands.

## Rejected archive transport control

Exact `go mod download -json path@version` can acquire archives even when MVS
only needs go.mod. A fresh isolated-cache control for `tidwall/pretty` v1.3.0
with only the committed go.mod checksum took 242 ms and fetched a 13,301-byte
archive in addition to the 42-byte manifest. The old native metadata oracle
`go list -mod=mod -m -json path@version` took 108 ms and fetched no archive.
These single network samples are acquisition costs, separate from the package
loading measurements. Neither invocation changed its input go.mod or go.sum.
The archive path also failed the existing manifest-only proxy fixture, so the
candidate now fetches exact `.mod` responses through bounded generic acquisition
actions. The unchanged fixture verifies missing-pin rejection, readonly loading,
offline replay and checksum mismatch without a ZIP file or manifest mutation.
