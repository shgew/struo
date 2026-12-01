# Rejected post-run metadata deduplication

On release `e54b6bfe959a1167157bc88d9ef8ddcc71843e7d` (binary SHA-256
`cd718951cff8e52fa9e156167482c23d5fea963ea993f5aaa574c017bda812b7`), a
512 MiB warm hit launched four separate `import pytest` version probes.
The `execve`-to-normal-exit intervals were about 83–84 ms each. The trace
and outputs show a cache hit with file sharding and a bound manifest, not
four executions of the pytest suite.

The prototype tried to reuse metadata from the fresh post-run fingerprint
probe when constructing the manifest. The stricter test in the retained
patch went red on the unchanged release: the test expected one post-run
import after a synchronized host-module mutation, while the unchanged
release probed twice. The unchanged stable-cache-hit example still passed.
This count is a diagnostic for redundant work, not a production contract.

Adversarial review found that a workspace manifest and an equal, resolved
target do not establish that the executed target was directly authored or
that the post-run evaluation observed the same resolver inputs. In
particular, a native resolver can synthesize an eager leaf in a workspace
with a manifest; configured invocations can also lack a pre-run binding.
The prototype did not carry the resolver's observations through that path.
It also parsed the result report while the metadata analyzer was still
live. We kept the independent checks rather than accepting those changes.
The patch is evidence of the rejected implementation, not a product change
or a measured speedup. It applies to `1acf1903a3bf8775c3a5dcf4903a24586e94e6af`.
