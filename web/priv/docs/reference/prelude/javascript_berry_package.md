# `javascript_berry_package`

Acquire one selected npm archive and encode Yarn 4.19.0's native cache ZIP
without running a dependency solver. `javascript_dependencies` generates
these targets for Berry updates.

The target verifies the registry archive's SRI before conversion, then
computes Yarn's native ZIP checksum and cache filename. The conversion uses
compression level 0, bounded archive expansion and a declared memory budget.
Deferred member finalization checks retained native checksums before exposing
the package tree or proposing an updated lock.

Configure `berry_yarn` on `javascript_dependencies` with the installed Yarn
4.19.0 CLI JavaScript file. The file's bytes participate in conversion identity.
See the [JavaScript dependency contract](/reference/prelude/javascript_dependencies)
for supported lock versions and update policies.
