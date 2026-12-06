# Autoresearch: reduce Struo local-hit latency

## Objective

Reduce end-to-end local cache-hit latency for the 15-target cache-comparison
workspace. Retain only changes that improve repeated release-build measurements
without weakening correctness, portability, structured logging, or graph
semantics.

## Metrics

- Primary: median local-hit latency (`local_hit_ms`, milliseconds, lower is better)
- Secondary: mean latency (`mean_ms`) and standard deviation (`stddev_ms`)

## How to Run

`./autoresearch.sh`

The script builds the release executable before measurement, warms the existing
local action cache, and measures 40 fresh command invocations after five warmup
runs. It starts the local benchmark server only when needed to populate an empty
client cache.

## Files in Scope

- `crates/struo-cli/src/main.rs`: process runtime and command dispatch
- `crates/struo-cli/src/logging.rs`: per-invocation logging setup and writes
- `crates/struo-cli/src/commands/graph/`: graph analysis and scheduling
- `crates/struo-frontend/src/`: manifest, module, and graph loading
- workspace manifests: allocator and release profile experiments

## Off Limits

- A persistent background process unless measurements show process startup is
  still the dominant controllable cost
- Platform-specific behavior in generic graph or cache interfaces
- Skipping required session logs
- Benchmark-only shortcuts that do not improve normal Struo workspaces

## Constraints

- Use `mise exec --` for every Rust command.
- Keep the public command and graph behavior compatible.
- Keep expensive filesystem and analysis work eligible for parallel execution.
- Run focused checks after every measured experiment and the full suite before
  handoff.
- Do not use em dashes in user-facing text.

## What's Been Tried

- Reusing one compiled Starlark program per invocation was a large improvement.
- Loading only built-in modules required by the workspace reduced the rebased
  local-hit mean from 61.6 milliseconds to about 30 milliseconds.
- A current-thread Tokio asynchronous runtime removed unnecessary kernel worker
  creation while the existing blocking pool retained parallel file and analysis
  work.
- Direct synchronized log writes removed the dedicated logging thread with a
  small stable improvement.
- Stripping the release executable did not improve latency.
- Research on Arachne and scheduler activations supports avoiding short-lived
  kernel threads. Struo now creates no asynchronous worker pool for this command.
- Research on mimalloc, snmalloc, and Hoard motivates testing a sharded allocator,
  but their largest gains target concurrent allocation. Mimalloc measured 25.75
  milliseconds in its stable repeat while the system allocator measured 25.13
  milliseconds, so the system allocator remains.
- The remote provider loads the authentication token through a blocking task for
  every request. The first wave can also establish duplicate data-plane channels
  because connection initialization is not single-flight.
- Resolving authentication once, single-flight channel setup, and skipping a
  throwaway single-endpoint probe reduced the stable clean-client remote median
  from 176.89 to 173.55 milliseconds.
- Retaining validated host tool identity outside disposable action state reduced
  the stable clean-client remote median further to 148.71 milliseconds.
- Mirroring remotely sourced action results through atomic, recoverable writes
  instead of forcing each cache file and directory to stable storage reduced the
  stable clean-client remote median to 41.57 milliseconds.
- Local blob encoding now borrows incompressible input bytes instead of copying
  them before the write. Large streamed remote reads reserve bounded capacity
  from their declared size to avoid repeated buffer-growth copies.
- Deferring construction of the remote network client until the first remote
  request reduced the stable local-hit median from 22.02 to 18.37 milliseconds.
- Remotely fetched blob contents stay synchronized before atomic rename, while
  their recoverable directory entry skips a parent-directory durability
  barrier. Two clean-client repeats measured 37.77 and 36.27 milliseconds
  median versus the 39.99-millisecond control.
- Cached file validation now hashes the file-blob header and file contents as a
  stream. Nine warmed samples measured 21.61 megabytes median maximum resident
  memory versus 23.17 megabytes before the change, a 6.7 percent reduction.
- Staged file restoration now streams into the declared output. Maximum
  resident memory stayed flat because allocator pages from the preceding cache
  fetch were reused, but the second full output allocation and copy are gone.
- Workspace include patterns with a literal first component now prune unrelated
  top-level trees. With 5,000 temporary unrelated branches, 40 runs measured
  11.36 milliseconds median with pruning versus 127.61 milliseconds when an
  equivalent wildcard forced full traversal.
- Module source composition uses clone-on-write. It borrows the built-in source
  when no custom files exist and reserves the exact combined capacity when
  appending custom files.
- Sharing immutable analysis metadata through atomic reference counting removed
  only about 75 allocations in the 15-target fixture and did not improve its
  timing, so the existing ownership layout remains.
- Reducing the workspace database synchronization level regressed the local
  median to 19.65 milliseconds. The immediate reverted control returned to
  18.98 milliseconds, so full synchronization remains.
- Graph loading evaluated the selected prelude twice per invocation: once to
  compile the analysis engine and once more to run resolvers. Resolvers now
  call into the engine's compiled prelude when both were selected from the
  same source. Fifteen `query targets` samples per starter on an unpublished
  non-LTO release build measured 89.9 to 64.7 milliseconds for the Cargo
  workspace, 164.3 to 99.2 for the Swift package, 158.5 to 96.2 for the Xcode
  workspace, 39.4 to 27.9 for Gradle and 25.4 to 18.6 for Nx, with 10 to 31
  percent lower maximum resident memory and byte-identical output.
- A command that ended while holding the only analysis engine spent 8 to 11
  percent of its samples freeing the compiled prelude. Retaining engine
  preludes in a bounded process cache measured a further 63.7 to 57.7
  milliseconds for the Cargo starter and 95.3 to 86.9 for Xcode.
- A Helix no-op build without the change tracker wrote about 53,000 session
  log lines (17 megabytes), almost all memory-only resource-pool admissions
  that never waited. Those now log at trace level; admissions that waited or
  hold a CPU or named slot stay at debug level. The same build writes about
  2,000 lines.
- The Tokio worker count does not matter for small queries: 1, 2 and 4
  workers measured 86.8, 87.3 and 86.6 milliseconds against 91.6 for 16.
- A whole-environment digest used to invalidate the build receipt and the
  settled graph when any inherited variable differed, including `OLDPWD` and
  `_`. Two sources fed it on Helix: the digest `host_cached_command` recorded
  for the resolver's five rustc probes, and the four `host_command` probes of
  target analysis (rustc sysroot, version and cfg, and `getconf`), which made
  the receipt keep a strict digest. Both are now asked again instead. A
  cached command is a re-runnable observation, and its metadata slot
  remembers up to 16 environment digests it gave the same output under. The
  receipt keeps the commands whose replay policy is to run again and
  remembers up to 16 environments they answered the same under; under any
  other it runs them at once and stays valid when every output is unchanged.
  Helix tracked no-op, median wall time: unchanged environment 13.2 to 12.5
  milliseconds, a new environment on every run 1,717 to 54.8, alternating
  between two environments 1,748 to 12.7. Cargo measured 70.6 in the same
  session. `RUSTC_BOOTSTRAP=1`, which changes `rustc --print cfg`, still
  misses the receipt and resolves the graph again.
- Still strict: a receipt whose resolver ran `host_command`, whose tools
  resolve through mise, or whose target kinds call `host_environment_sha256()`
  or declare actions that inherit the parent environment keeps the
  whole-environment digest. A continuous integration job whose environment
  carries a run identifier pays one round of probes for a cached-command
  workspace and a full validation for these; neither was measured in CI.
- Open: without the change tracker a Helix no-op measured about 1.1 seconds
  against 68 milliseconds for Cargo. About 240 milliseconds derive the graph
  and read the settled snapshot; the rest visits 845 cached actions. Assembling
  transitive dependency inputs on the scheduling thread took 18 percent of
  sampled CPU.
- Second checkout of Helix with a warm local store, against Forge 0.1.3 and
  mr-boxington 2.0.0 (scratch runs, non-LTO build, 16 cores, three samples):
  15.0 seconds to 1.92 to 1.95. Cargo 16.4, mbx 8.8, Forge 2.4 to 2.6. Three
  causes: the checkout guard pinned every crate that reads `env!("OUT_DIR")`,
  `cc` 1.2.65 ignores `CARGO_TRIM_PATHS_REMAP` so C objects embedded the
  checkout, and the settled graph was private to the checkout that wrote it, so
  seven resolution rounds ran again. The settled graph is now also stored under
  the cache directory with the workspace path folded into a marker, and
  `cargo_source` materializes before dependent analysis so glob observations
  hold. What remains: about 0.35 seconds loading, 0.8 restoring 509 source
  trees, and four actions for the `tree-house-bindings` build script, which
  embeds `CARGO_MANIFEST_DIR`.
- Rejected for that scenario: a checkout-independent analysis memo key alone
  (arguments and observations still name the checkout), and asking for every
  locked crate's index metadata in one round (no change in expansion time).
- Glob expansion canonicalized every match, one `readlink` per path component.
  A Helix leaf edit made 127,000 `readlink` calls on the main thread; resolving
  the walk root once leaves 5,700 and took the settled-graph check from about
  190 to 120 milliseconds.
- Edits with `[local_execution_state]` enabled, same session: leaf edit 2.25 to
  2.39 seconds against Cargo 1.52 to 1.72; core edit 1.32 to 1.40 against Cargo
  2.28 to 2.30. Stateless edits stay at about 6 and 10 seconds. The leaf edit
  spends 1.16 seconds in the library rustc and 0.44 in the link, the same work
  Cargo does, and about 0.7 seconds before rustc starts.
- Open, from a leaf-edit syscall trace: the main thread opens 13,700
  directories of which 2,475 are distinct, because each glob expansion walks
  its package again; graph loading and validation use one thread for the first
  0.3 seconds; both build scripts of `helix-term` run again on a source edit;
  the library rustc starts about 90 milliseconds after its inputs are ready.
- Open: the cold Helix build measured 23 to 25 seconds against 15 to 17 for
  Cargo, mbx and Forge.
- One command validated its loading inputs four times (twice while loading,
  once for the derived-graph record, once for the settled-graph record), and
  each pass walked the workspace again. A reading scope now confirms each
  file, listing and membership statement once per command, and native project
  discovery lists each directory once per scan. On a Helix leaf edit with
  local execution state, reusing the settled graph went from 0.29 to 0.13
  seconds and main-thread system calls from about 245,000 to 60,000. Wall
  time stayed at 2.2 to 2.4 seconds against Cargo's 1.5 to 1.7, because rustc
  (1.16 seconds) and the link (0.44) dominate.
- Validating source patterns on scoped threads bounded by the CPU slots made
  no measurable difference on Helix.
- A cold Helix build spent about 4.3 seconds in seven sequential registry
  metadata rounds that decoded every release of every index file in
  Starlark. With a lockfile, the first round now requests every locked
  package's index and reads only pinned versions, widening to the complete
  indexes when the selection fails or backtracks. Cold wall time went from 23
  to 25 seconds to 18.8 to 20.9, with one metadata round.
- The earlier cold comparison was not like for like: the Struo run started
  with empty stores and fetched 297 index files and 240 crates, while Cargo,
  mbx and Forge kept a populated `CARGO_HOME`. In one session Cargo measured
  16.4 and 17.5 seconds with a populated registry and 18.2, 18.2, 19.9 and
  22.3 with an empty one, against 18.8, 19.0 and 19.5 for Struo with empty
  stores. Struo is level with Cargo when both download, and 2 to 3 seconds
  behind a Cargo that already has its registry.
- Rejected: letting HTTP fetches run without a CPU slot, with targets in
  flight and worker lanes raised to the number of default-sized memory
  reservations (42 on the 16-core host). Ninety percent of the 297 index
  fetches finished 0.3 seconds sooner, a slow straggler removed the gain in
  the round's total, crate downloads took 2.7 times longer each for the same
  total, and wall time was unchanged within noise (20.7 against 20.9 in back
  to back runs).
- A target's available inputs are those of its whole dependency closure, and
  the scheduler merged each dependency's complete map into every dependent on
  its own thread: 1.25 seconds of a cold Helix build and 0.18 of a leaf edit,
  with about 98 percent of the merged entries already present. Each outcome
  now carries a layer holding only what the target added or changed above its
  dependencies' layers. The scheduler hands a dependent a list of layers and
  the task that builds the target flattens them, visiting a shared layer once.
  The flattened map is the one the ordered merge gave, so cache keys and
  outcome records are unchanged; an outcome that lost an inherited path, or
  one a snapshot restored, stands as a complete layer. A randomized test
  compares the two over 200 graphs with shared paths, changed entries and
  removals. The cache of merged definition inputs is gone, because definition
  dependencies are layers like any other. Reading dependencies on the
  scheduler thread went from 1,248 to 40 milliseconds on the cold build, with
  134 milliseconds of flattening spread over worker threads, and that
  thread's CPU between seconds 3 and 10 went from 2.13 to 0.79 seconds.
- Wall time after that change, same session. Leaf edit with local execution
  state, median of five, two rounds: 2,118 and 2,100 milliseconds before,
  1,948 and 1,988 after, Cargo 1,452 and 1,514. Cold build with empty stores:
  18.8, 18.8 and 18.8 seconds after, against 19.2 before on the one run
  without a slow index fetch (21.5 and 22.9 with one), Cargo 17.6, 18.2 and
  18.6 with an empty registry and 16.3, 16.3 and 16.4 with a populated one.
  From the first compiler start to the end the cold build takes 15.1 to 15.4
  seconds before and after, so the scheduler thread was not what held ready
  actions back.
- Open, measured on the cold build after that change: Struo's own process
  uses about 14 CPU seconds against 90 for the compilers. On the scheduler
  thread, applying deferred expansions costs about 0.38 seconds (hashing
  target ids while validating an expansion, updating build state, validating
  targets). Compressing outputs into the store and hashing them cost about
  0.5 and 0.25 seconds. Before the first compiler starts, 0.5 seconds go to
  startup and loading, 0.7 to index fetches, 0.9 to single-threaded
  resolution, and 1.1 to source downloads and lowering; a slow index fetch
  adds seconds to that phase. On a leaf edit, rustc (1.16 seconds) and the
  link (0.44) leave about 0.35 seconds of Struo overhead, including both
  `helix-term` build scripts running again.
- Cold build before the first compiler start, Helix with empty stores. Every
  `fetch_response` and `download` action built its own HTTP client, so each
  request loaded 112 certificate roots and opened a new TLS connection. One
  client per kind for the process cut the median index request from 34 to 9
  milliseconds and the median crate download from 41 to 17. The log shows 16
  connections opened at once and then one HTTP/2 connection reused 296 times.
- Deferred request arguments were copied five times per request: out of
  Starlark through erased serde, into the typed request, back to JSON, back
  into Starlark, and out again at the callback's return. In the 0.9 seconds
  after the last index response this was 232 of 759 milliseconds of CPU in
  `defer_graph` alone, plus 48 converting the return value and 45 parsing it.
  Now `defer_graph` converts arguments once with a direct walk that produces
  what `to_json_value` produces, the typed request holds them behind a shared
  pointer, and a returned request whose arguments still equal that conversion
  keeps it. An edited request is converted as before. The same window costs
  349 milliseconds, 48 of them in `defer_graph`. The callback context is built
  without cloning the inputs, and the record of a finished expansion is
  written on a blocking thread under the expansion's reservation (61
  milliseconds off the path).
- Interleaved cold builds, three rounds. Before these changes: 20.9, 19.9 and
  20.7 seconds, first compiler at 5.7, 3.2 and 4.1. After: 17.9, 18.7 and
  18.5, first compiler at 2.3, 2.4 and 2.3. Cargo in the same rounds: 20.1,
  20.5 and 17.6 with an empty registry, 17.0, 17.8 and 16.8 with a populated
  one. Cargo prints its first `Compiling` line at 1.9 and 3.2 seconds with an
  empty registry. The final code interleaved with Cargo: 17.9, 18.2 and 19.3
  seconds, first compiler at 2.4, 2.4 and 3.7 (in the third round a tenth of
  the index requests took 0.6 seconds), against Cargo at 17.4, 18.4 and 17.7
  with an empty registry and 16.9, 16.9 and 17.1 with a populated one. From
  the first compiler start to the end Struo takes 15.4 to 15.8 seconds, so
  what separates the two is the time before it.
- Leaf edit, same session, median of five, two rounds: 2,079 and 2,047
  milliseconds before these changes, 2,034 and 2,099 after, Cargo 1,483 and
  1,598. Unchanged, as expected for changes to the cold path. No-op: 9 to 11
  milliseconds, Cargo 70 to 72.
- `handoff_admission::schedule_admission_rejects_before_batches_and_a_fitting_single_worker_runs`
  fails here: a two-worker schedule under a 1 GiB limit is accepted. A binary
  built from the unchanged base commit accepts the same schedule, so the
  failure predates this work or depends on the host.
- The index CDN answers 3 to 8 of the 297 requests after 0.5 to 0.7 seconds,
  whatever their size, with `x-cache: HIT` and mostly `age: 0`. They decide
  when the metadata round ends: without one the first compiler starts at 1.7
  seconds. A second request for the same file on another connection 150
  milliseconds later finished together with the first (0.45 to 0.53 seconds
  itself), so the wait belongs to the object, not the connection, and hedging
  does not help. Cargo waits for the same responses.
- Rejected: HTTP observations without a CPU slot. Over four interleaved rounds
  the last index response arrived at 0.96, 0.79, 1.36 and 1.18 seconds against
  1.51, 1.33, 1.32 and 1.35, which is the straggler lottery, and concurrency
  stayed at 16 because the scheduler admits one target per slot. Reverted.
- Rejected: `defer_graph` returning an opaque declaration instead of a
  dictionary. It removed one more copy but modules and tests read and edit the
  returned request, and three interleaved rounds showed no difference from
  keeping the dictionary (first compiler 0.91 to 0.98 seconds after the last
  index response against 1.00 to 1.06).
- Prelude schema evaluation on a cold cache went from 250 to about 188
  milliseconds and 40 milliseconds less processor time. Each built-in file was
  parsed twice, once only to learn its function names; the build now records
  those names per file, so the runtime parses each file once. The module is
  released on the evaluating thread after the result is handed back, which
  takes the 25 to 30 milliseconds of teardown off the path the command waits
  on. Measured as time until an unknown target is rejected with an empty
  schema cache, ten interleaved rounds: 455 against 413 milliseconds.
- Rejected: parsing ahead on a second thread while the first compiles. It
  reached 176 milliseconds but used 50 milliseconds more processor time than
  parsing in place, and a byte budget instead of a two-file queue changed
  nothing. Both threads ran at about half speed: a syntax tree allocated on
  one thread and freed on the other contends on the system allocator's arena.
- Source downloads are at the transport floor. curl fetches all 319 locked
  Helix crates (53 megabytes) in 0.52 to 0.67 seconds at 16, 64 or 240
  parallel streams over HTTP/2; Struo fetches and extracts the 240 it needs
  in 0.38 seconds. More concurrency cannot shorten the wait before lowering.
- Rejected: downloading every locked crate up front to skip the index. Helix
  needs about 25 of the 53 megabytes; 28 are Windows-only crates.
- Source downloads now overlap the solver. A first attempt walked the lock
  graph against index entries without activating features and requested 252
  sources where building `hx` needs 240. The kept version reads the version
  graph from the lockfile, runs the solver's own feature and platform
  activation over it (`_cargo_compile_contexts` in a mode that returns nothing
  instead of failing), and emits one `cargo_source_set` per workspace package
  holding the sources that package's units reach. It runs as a second
  callback over the same index observations, and each package's promises
  demand its own set through `build_deps`. On Helix it requests exactly the
  240 sources selection requests, and the downloads start 0.3 seconds after
  the last index response instead of after the 0.4 second solver expansion.
  The callback costs a little under half of the solver expansion in processor
  time, mostly parsing the pinned index rows a second time. Measured
  on 16 free cores over three interleaved cold rounds, the first compiler
  starts 0.79 to 0.81 seconds after the last index response with the
  prefetch, against 0.94 to 1.16 seconds without it, and the cold build takes
  19.5, 17.2 and 17.1 seconds against 21.4, 17.7 and 17.5. The first round
  reached the registry seconds later for both binaries, so the steady gain is
  the 0.15 to 0.35 seconds before the first compiler; the rest of the 0.4 to
  0.5 second wall difference is within run-to-run variation at this sample
  size. In the same rounds Cargo took 16.9, 18.0 and 18.3 seconds with an
  empty registry and 16.4 seconds with a populated one. Leaf edits are
  unaffected by the prefetch (medians 1.95 to 2.05 seconds with and without
  it) and stay behind Cargo's 1.53 to 1.55 seconds; a no-op takes 10
  milliseconds against Cargo's 78 to 93. With about one core the extra
  callback cannot overlap anything and the first compiler started 0.2 seconds
  later.
- Open before the first compiler: the first expansion spends roughly 55
  percent in the Starlark solver and 30 percent converting the arguments of
  the per-consumer lowering requests, each of which carries the whole
  resolver state. Compiling the prelude's functions (about 100 milliseconds)
  is what remains of schema evaluation; shipping the schema record with the
  binary would remove it, but the record can only be computed by the evaluator
  itself, so it needs a generation step outside the build script.

## Primary Research

- [Mimalloc: Free List Sharding in Action](https://www.microsoft.com/en-us/research/publication/mimalloc-free-list-sharding-in-action/)
  uses page-local free-list sharding to improve locality and reduce contention.
- [snmalloc: A Message Passing Allocator](https://www.microsoft.com/en-us/research/publication/issm-2019-proceedings-of-the-2019-acm-sigplan-international-symposium-on-memory-management/)
  batches cross-thread deallocation without locks.
- [Hoard: A Scalable Memory Allocator](https://people.cs.umass.edu/~emery/pubs/berger-asplos2000.pdf)
  uses per-processor heaps to reduce false sharing and bounds memory blowup.
- [Arachne: Core-Aware Thread Management](https://www.usenix.org/conference/osdi18/presentation/qin)
  demonstrates the latency cost of kernel-managed short-lived threads and uses
  one long-lived kernel thread per assigned core.
- [An Implementation of Scheduler Activations on NetBSD](https://www.usenix.org/conference/2002-usenix-annual-technical-conference/implementation-scheduler-activations-netbsd)
  distinguishes cheap user-level scheduling from more expensive kernel thread
  creation, synchronization, and disposal.
- [Rust `Vec` documentation](https://doc.rust-lang.org/stable/std/vec/struct.Vec.html)
  describes contiguous allocation, capacity reservation, and the reallocation
  required when length exceeds capacity.
- [Rust clone-on-write documentation](https://doc.rust-lang.org/std/borrow/enum.Cow.html)
  provides the borrowed-or-owned primitive used for unchanged module source.
- [Rust atomic reference counting documentation](https://doc.rust-lang.org/std/sync/struct.Arc.html)
  documents shared ownership and its atomic reference-count cost.
- [The Slab Allocator](https://www.usenix.org/conference/usenix-summer-1994-technical-conference/slab-allocator-object-caching-kernel)
  motivates object reuse for stable kernel allocation workloads. Struo's
  short-lived, size-varying command allocations did not justify a custom slab.
- [Magazines and vmem](https://www.usenix.org/legacy/event/usenix01/full_papers/bonwick/bonwick_html/)
  shows how per-processor object caches reduce allocator contention. Struo's
  current-hit path is primarily single-threaded, so removing allocations had
  more value than adding another allocator layer.
- [Linux zero-copy receive documentation](https://www.kernel.org/doc/html/next/networking/iou-zcrx.html)
  describes a specialized network receive path with kernel and hardware
  requirements. It is not portable enough for Struo's generic cache client.
