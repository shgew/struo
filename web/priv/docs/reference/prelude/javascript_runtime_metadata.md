# `javascript_runtime_metadata`

Observe the selected Node.js runtime version as a cacheable graph action.
`javascript_dependencies` generates one target for npm updates so engine
selection reads a declared output instead of running a process while loading
the graph.

The action writes the runtime version as JSON to `body`, denies network
access and keys the result by the selected runtime identity. Deferred npm
resolution reads this output alongside registry metadata. Settled read-only
queries replay the recorded graph without running the probe.
