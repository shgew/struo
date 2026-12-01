# Rejected post-run observation handoff

The release prototype used one fresh metadata evaluation for both portable
discovery binding and the manifest. The stable 512 MiB discovery and
changed/broken host-import Shellspec examples passed on the candidate. The
new one-import assertion failed as expected on the published `1acf1903`
release. The prototype patch applies to `3c962eeb`.

An adversarial control used an unchanged interpreter wrapper whose `-c`
branch reads a marker outside the workspace. The pytest body creates the
first marker. The first metadata import after that creates a second marker
and runs real Python, returning the original pytest version. The next probe
returns `99.1.0`. Neither the wrapper nor the interpreter changes. With the
same one-case suite, the published release left the manifest unbound and
the candidate bound it. That is a freshness regression, not a speedup.

To reproduce in a throwaway directory, use the fixture and wrapper under
each arm, replace the absolute scratch prefixes with paths for that arm,
and point the wrapper at the pinned pytest Python. Make the wrapper
executable and remove both marker files before running. Run
`struo -C <fixture> --memory-limit 512MiB --format json test tests` with
`STRUO_CACHE_PROVIDER=local` and `STRUO_CHANGE_TRACKER=0`. Inspect the
manifest's `discovery_fingerprint`; both arms should report the test passed.

Review also found that rejected observations could still supply manifest
metadata, unsupported observations and deferred replay could lose valid
bindings, and formatting complete observations could log command secrets.
No product changes from this draft were shipped. A new design must retain
the independently fresh path for opaque probes, or establish a complete
declared observation boundary before reusing the answer. Executable
identity before and after a command does not describe mutable sibling state.
