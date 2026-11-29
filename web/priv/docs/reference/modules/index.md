# Modules

Struo graph modules are Starlark files that export graph primitives. The primary
exported primitive is a target kind: a schema, an optional resolver that expands
locked dependency metadata into targets, and an optional implementation that
turns one target into cacheable actions. Built-in and project target kinds use
the same public contract, so a project can add a target kind without changing
Struo itself.

The experimental Go workspace resolver uses typed deferred targets to settle
native requirements before publishing package actions. Its resolver-owned
`go_module_metadata` targets acquire one explicitly requested manifest;
`go_resolved_graph` records the settled mapping. `go_package_probe` evaluates
files and imports offline against that mapping, and `go_package_dependencies`
assembles a native-layout module cache for one consumer. These kinds are
implementation records, not alternatives to declaring `go_workspace` or
ordinary Go package targets. Metadata/source authentication uses native
checksums, while version selection stays in Starlark. Incomplete deferred
catalogs fail graph inspection and test selection instead of omitting targets.
The seed exposes its ready promise and the `go_` and `go-module-` selectors;
it does not establish package names through a pre-selection native catalog.
The post-MVS authenticated package probe assigns the actual package/test names.
See [`go_workspace`](/reference/prelude/go_workspace) for current limits.

### Go requirement previews

The experimental `go_module_resolution` kind accepts `manifest` (default
`go.mod`), `workspace_file`, `go`, and `propose_updates` (default `false`).
With `propose_updates = true`, standalone modules and workspaces emit native
manifest and checksum copies beneath the settled result's `proposed` output directory.
Starlark reconciles root requirements with MVS, retaining selected versions as
explicit roots and marking newly added requirements indirect. It repeats
metadata acquisition and selection until the proposed requirements settle.
Existing comments, directives and historical checksum records are preserved.

This is conservative graph reconciliation, not `go mod tidy`, `go get`, or
`go work sync`. It does not discover new versions or prune unused requirements.
Workspace members retain only requirements from their own declared dependency
closure, upgraded to the workspace-selected versions. Unrelated member roots
are not copied into their manifests. The workspace file and existing member
checksums are preserved; newly acquired checksums go into `go.work.sum`.

Missing checksums are acquired by exact-version native Go requests, using the
configured module proxy, checksum database and private-module policy. Existing
supported checksum pins are always verified. Source archive checksums are
acquired only for the final selected module versions. Disabling the checksum
database explicitly retains native Go's trust-on-first-use behavior.

Ordinary resolution still rejects missing checksums and requirements that need
updating. Preview builds never mutate source files. They also emit
`transaction.json` next to `proposed`, with original native-input and parsed
configuration preimages, including explicitly observed absent checksum files.
Use `struo edit sources --file <transaction.json> --outputs <result-directory>
--check` to validate without changes. Omit `--check` only to explicitly apply
the proposal while other source writers are quiescent. Changed inputs reject
the whole proposal. Publication is recoverable, not a multi-file atomic rename.

The resolver-owned `go_resolved_graph` carries proposed bytes in
`proposed_files` and original input guards in `source_guards`, alongside
`resolution` and `_default_test_roots`.
Generated Go targets carry `_go_toolchain` observations and acquisition targets
also carry `_go_download_policy`. These resolver-owned maps retain the selected
driver identity and effective nonsecret verification policy through deferred
expansion, rather than probing native commands again during action analysis.
Package probes use `_affected_srcs` to select tests conservatively for module
manifest changes. Their staging inventory is broader than test ownership;
generated package targets retain precise source, embed and runtime-data edges.

Built-in analysis loads the target-kind families needed by the graph together
with their helper dependencies. Workspace module identifier references to
exported built-in helpers also load those helpers' owning families and declared
dependencies, even when every selected target kind is custom. Names in comments
and string literals do not select families. Shared, ecosystem-neutral utilities remain
available across families; toolchain-specific helpers do not need to be loaded
for unrelated targets. This keeps analysis work proportional to the graph
without changing the schemas available through discovery.

Struo caches evaluated target-kind and native-project schemas between
invocations. Changes to module source or the Struo executable invalidate these
records. Missing, corrupt, or unwritable cache entries do not prevent schema
queries or builds: Struo evaluates the modules again. Clearing the cache also
forces evaluation on the next invocation.

Workspace schema discovery shares one built-in prelude evaluation between
target-kind and native-project discovery. Struo records built-in target kinds
before evaluating workspace declarations, so a workspace declaration cannot
hide a duplicate built-in kind. Workspace examples still resolve relative to
their module package.

Bazel workspace seeds accept a nonconfigurable `env` map, forwarded to
discovery, analysis, generated targets, and execution. Empty values override
inherited host variables, while native action environments from `aquery` take
precedence. The default executable falls back to `bazelisk` only when `bazel`
is missing; custom executable names and paths are never silently replaced. See
[`bazel_workspace`](/reference/prelude/bazel_workspace).

Bazel workspace `test_query` selects default test roots independently of build
targets. Only enumerated test rules returned by the query become default test
roots; explicit test requests are unchanged. Native test command filters are
not inferred from `.bazelrc`.

Bazel owned actions use declared inputs, outputs and environments. Complete
`toolchain_inputs` fingerprint implicit host toolchain dependencies before
enabling spawn caching. Fresh spawns remove their declared outputs before
execution, matching native Bazel; cache hits restore them instead.
Aliases and manifest-mapped runfiles are materialized
by value and remain cacheable. Test execution stays uncached, with additional
runtime environment declared through `test_env`. Required unsupported native
actions delegate to Bazel and remain uncached by Struo. These declarations do
not provide hermetic remote execution or cross-host cache portability.

Built-in Apple target kinds use Xcode tool discovery on macOS and the registered
xtool Darwin Swift SDK on Linux. The existing `xcode_developer_dir` attribute
pins Xcode's `Developer` directory on macOS or a Darwin SDK bundle's `Developer`
directory on Linux. Linux iOS device targets default to ARM64, independently of
host architecture; `archs` still overrides library architectures. Compiler,
SDK, resource-tool, and environment identities partition Linux action caches.
Signing actions invoke `rcodesign` with ad-hoc signing and no timestamp service.
Providers, action declarations, and resource budgeting are unchanged. The
Linux starter is discoverable through `struo query example apple_application
apple-application-linux`, and the same example is available through MCP.
See [Build iOS Applications on Linux](/guide/graph/apple/linux) for setup and
unsupported macOS runtime and resolver workflows.

Apple bundle target kinds preserve embedded framework trees, including versioned
macOS frameworks. Framework signing declares the complete signed tree as its
output instead of assuming where the signature lives. macOS applications expose
`app_executable` under `Contents/MacOS`, place their property list and signature
under `Contents`, and embed frameworks under `Contents/Frameworks`. Application
resources, asset catalogs, and dependency resource bundles use
`Contents/Resources`, as do dependency resource bundles inside macOS test bundles.
The `macosx` platform alias uses the same application layout. Native Xcode
application script settings describe these paths too. iOS application paths
are unchanged. `app_files` retains the selected platform's paths, so consumers
should use the provider rather than constructing an executable path.
An existing generated macOS application with a root `Info.plist` is removed
before rebuilding, preventing legacy flat files from invalidating its signature.
The `apple-application-macos` starter is available through target-kind example
discovery. Builds remain ad-hoc signed; Developer ID signing and notarization
must operate on a private copy outside the cached graph.
Resource `.bundle` and `.help` directories retain their complete trees, including
when discovered inside synchronized Xcode groups. Synchronized groups also
include CSS, HTML, and JavaScript files as bundle resources. Explicit folder
references preserve their directory names and contents rather than compiling
source files found inside them.

Native Xcode build phases receive dependency products in `BUILT_PRODUCTS_DIR`,
including transitive runtime frameworks and the executable from a package tool
represented as an application. Declared product inputs also retain their native
subdirectory layout. Scripts receive the selected developer and toolchain paths.
Package tools declared through target dependencies are resolved even when the
package does not export a separate executable product.

Swift package targets use single-worker batch compilation unless they request
whole-module optimization. Explicit package compiler flags follow the defaults,
so a package can still disable batching.

Packages imported from Xcode use the Debug package configuration when the
selected Xcode configuration name contains `debug` or `development`, ignoring
case, and Release otherwise. This matches Swift Build, independently of native
project optimization settings or compilation conditions. The mapped package
configuration controls both the automatic `DEBUG` definition and conditional
Swift and C-family settings declared in the package manifest, including macro
targets and their host dependencies.

Xcode imports preserve Swift language settings, including bare-slash regular
expressions, strict concurrency, and approachable concurrency defaults. Explicit
feature overrides take precedence over defaults. On macOS, string catalogs
compile into localized `.strings` and `.stringsdict` resources. Code targets
that enable `STRING_CATALOG_GENERATE_SYMBOLS` also compile the generated Swift
symbols; catalogs inside localized variant directories do not generate symbols.
AppleScript resources compile from `.applescript` into `.scpt` files with
`osacompile` on macOS. Scripting dictionaries remain `.sdef` bundle resources.

macOS XCTest bundles run through Xcode's `test-without-building` harness,
with or without an application host, using the binaries built by Struo.
Swift Testing-only bundles continue to use the structured event-stream runner.
The generated test-run configuration is cacheable and deterministic; test
execution continues to run fresh.
Test settings come from each scheme's default test plan, or its first plan
when no default is marked. Alternative plans do not add exclusions or arguments.

`apple_test_bundle` accepts runtime executables through `test_tools`, separately
from linked dependencies and host applications. Swift package imports populate
this role with first-party executables. Swift package `process` resources
flatten ordinary files while preserving localized and compiler-managed bundles;
`copy` directories retain their hierarchy. Xcode imports accept `build_settings`
overrides after native settings and preserve only test exclusions shared by all
scheme references to a bundle. Completed passing or failed XCTest inventories supersede
conditional source declarations only when their totals match observed cases.

On macOS, an explicit `CODE_SIGNING_ALLOWED=NO` omits signing entitlements and
the expanded signing identity from imported targets. Struo still seals bundles
ad hoc for local integrity checks. This configuration disables capabilities
that require authorized signing; it does not grant access to those capabilities.

Rust build scripts compile for the execution host with the same effective
`debug_assertions` setting as their consuming crate. An explicit
`-C debug-assertions` setting takes precedence; otherwise assertions are enabled
at optimization level `0` and disabled at other levels, including `-O`.
Repeated settings use the last value, matching `rustc`. Only this derived setting
is passed to the build-script compiler, not arbitrary target compiler flags;
host target selection and the default unwind panic strategy are preserved.
Build-script `OPT_LEVEL` and `DEBUG` environment variables describe the crate's
optimization and debug information, not the build-script executable's profile.

## JavaScript workspace builds

`javascript_dependencies` is an experimental frozen-lock dependency reader.
Declare it next to the workspace's `package.json` and native lockfile:

```toml
[[target]]
name = "dependencies"
kind = "javascript_dependencies"
```

It reads pnpm lockfile version 9, npm lockfile versions 2/3, Yarn Classic,
Yarn Berry metadata versions 6/8/10, and Bun text lockfile versions 1/2.
Set `lockfile` when more than one lockfile is present. The resolver reads
workspace manifests without network access and emits `javascript_package`
fetch targets and `javascript_node_modules` layout targets. Use
`struo query targets` to find the generated IDs. The root layout is
`node_modules`; member layout IDs encode their directory, for example
`packages+a.node_modules` for `packages/a`.

Each package fetch verifies its native content pin through `download`.
pnpm layouts retain peer snapshots in an isolated virtual store; npm and Bun
retain lockfile install positions. Yarn uses a deterministic hoister rather
than reproducing every native hoisting choice. Berry requires
`nodeLinker: node-modules` or `pnpm` and a committed `.yarn/cache`:
its checksum authenticates Yarn's ZIP, not the registry tarball. Fetches
share immutable content across workspace members. Each member layout waits
only on its closure, including linked members and dependencies visible from
the workspace root. Building `dependencies` waits for every member instead.

The graph path writes relative `.bin` links, not checkout-specific pnpm
shims, and produces no native installer state files. Existing host-installed
test, lint, Nx and Turbo inputs omit volatile state inside `node_modules`,
including `.modules.yaml`, `.pnpm-workspace-state*.json`, `.vite` and `.cache`.
Host-created `.bin` shims are not rewritten by that filtering.

This path does not update lockfiles yet. A stale lock produces a structured
diagnostic with a native repair command; the native manager remains the
lockfile writer. Git/file dependencies, patches, catalogs, lifecycle/native
builds, private registry authentication, Bun binary locks, PnP, libc
selection, complex workspace globs and competing Berry peer providers are
not supported. Use the native installer when those features are required.
Workspace range checks support numeric versions, caret, tilde, comparators,
wildcards, hyphen ranges and alternatives; other linked ranges need the
native resolver. Full native peer resolution and resolution-configuration
freshness remain experimental limitations.

### JavaScript resolution callbacks

The experimental `javascript_resolve_pnpm(manifests, metadata, lock = None)`
helper performs a pure Starlark resolution round for pnpm v9. `manifests` maps
workspace-relative member directories to decoded `package.json` objects; the
empty key identifies the root. `metadata` maps registry package names to
decoded registry responses containing `versions` and `dist-tags`. `lock` is
the previous decoded native lock, when available. The helper does not fetch
metadata, run a package manager, or write source files.

It returns one of these records:

- `{"status": "metadata", "packages": [...]}` requests missing registry
  metadata, sorted by package name. It exposes no provisional lock or final
  consumer targets.
- `{"status": "conflict", "code": ..., "message": ...}` reports a
  selection conflict, unsupported policy or bounded-resolution limit.
- `{"status": "resolved", "lock": ..., "lockfile": ...}` supplies the
  selected native lock object and deterministic YAML bytes.

The restricted solver handles registry dependencies and npm aliases,
workspace links, distinct provided-peer contexts, optional reachability,
compatible prior pins and retained unknown lock fields. Required paths
upgrade optional-only snapshots. Existing integrity pins cannot silently
change when a registry response changes. Missing required peers, workspace
peer providers, nested contextual peer providers, multiple peer names with
aliased providers, conflicting prior child pins across contexts, overrides,
patches, catalogs, package extensions and
unsupported lock settings produce conflicts rather than guessed locks.
Optional platform packages remain recorded in the portable lock; the
selected member layout applies the host's platform rules.

`javascript_select_version(metadata, spec, locked = "")` supplies the
npm-range/pnpm-default selection policy used by that solver: a compatible
prior pin, then an eligible `latest` tag, then the highest satisfying
nondeprecated release when one exists. Explicit tags and pnpm's `*` latest
preference can select a prerelease; ordinary ranges retain npm's prerelease
exclusion rules. This is not a universal policy for every package manager.

`javascript_resolve_yarn_classic(manifests, metadata, lock = "", active_members = None)`
provides Yarn Classic's separate selection and native v1 writer. It retains
compatible descriptor pins and their child ranges, otherwise prefers an eligible
`latest`, then the highest satisfying version, including deprecated releases.
Ordinary `*` excludes prereleases. Workspace links use compatible native ranges.
`active_members` limits the roots whose closures must settle; matching local
workspaces reached transitively are included without resolving unrelated members.
The result requests missing metadata, reports a structured conflict, or returns
settled entries, selected metadata, reached members and native lock bytes.
Classic aliases with the same archive can retain distinct child dependency
instances. Their layouts share one fetch when the exact archive URL and
integrity agree. Different retained acquisition tuples have distinct fetch
targets, even for the same package version, so independently settled members
cannot publish conflicting target definitions.

`javascript_resolve_npm(manifests, metadata, lock = None, active_members = None, node_version = "")`
selects public registry dependencies and writes native package-lock v3 records.
It retains compatible native positions, archive pins, child ranges and unknown
fields. New choices stay nested below their requesting package or workspace,
so independent members cannot compete for a new global hoist position. Native
Node resolution is preserved; the result is not npm's maximally hoisted tree.
The helper returns metadata requests, a conflict, or `lock`, `lockfile` and
reached `members`. `node_version` is required when metadata contains Node
engine constraints. The graph adapter supplies the observed Node version.
Selection follows npm's tag, deprecation and engine preferences rather than
pnpm's or Yarn Classic's preferences. Derived `dev`, `optional` and
`devOptional` lock flags are omitted instead of retaining stale classifications;
native installation derives reachability from the recorded dependency edges.

`javascript_resolve_bun(manifests, metadata, lock = None, active_members = None, registries = None)`
selects public registry dependencies and writes native Bun text lock v1/v2
tuples. It preserves compatible archive tuples, install positions, workspace
declarations and unknown lock fields. New choices use nested Node positions;
the output is not Bun's maximally hoisted tree. `registries` maps the empty
scope and optional named scopes to registry URLs, so retained empty archive
URLs keep their native registry meaning. Bun's own tag/deprecation preference
is separate from npm's engine-aware selection. The result shape matches the
npm helper. Unsupported contextual peers, bundles, overrides, package extensions, catalogs,
patches, trusted lifecycle builds, dependency-class collisions and prerelease
ranges fail explicitly. Exact prereleases and tags are supported.

`javascript_resolve_berry(manifests, metadata, lock = None, active_members = None, registries = None)`
selects npm/workspace descriptors and retains compatible native locators,
checksums and unknown entry fields. Alias descriptors consult the remapped
descriptor's retained resolution. New ranges select the highest compatible
nondeprecated release, rather than Classic's `latest` preference. The helper
returns metadata requests, a conflict, or settled `entries`, `archives` and
reached `members`. A separate per-locator action verifies the registry SRI
and uses Yarn 4.19.0 only to encode the native ZIP and checksum. Deferred
finalization validates retained checksums, groups descriptors by locator and
writes native metadata-version-10 locks. Peers, platform conditions,
extensions and installation overrides fail explicitly.

The experimental deferred-graph integration connects these helpers to
`javascript_dependencies` with `resolution = "update"`. Set `lockfile` to
`"pnpm-lock.yaml"`, `"package-lock.json"`, `"bun.lock"` or `"yarn.lock"` when no lock exists and supply a nonempty
`metadata_generation`. Each generation identifies an authorized registry
refresh: reusing it permits cache replay of the same observations, while a
new value requests fresh metadata. Registry URLs and the generation are
keyed; this is not an automatic TTL or conditional HTTP refresh policy.

`javascript_registry_metadata` acquires one registry response through
`fetch_response`, with a 16 MiB bound, an explicit refresh identity and a
public-registry trust identity. Local caches and shared filesystem object
stores support the required atomic conditional creation. HTTP and Tuist
cache providers currently reject registry observations rather than weakening
their authority. `javascript_runtime_metadata` supplies npm's selected Node
version through a cacheable, network-denied action. Neither target runs a
package-manager resolver.
Exported `javascript_resolve_registry_round` callbacks read only declared
producer outputs, select versions and contexts in Starlark, and request
further metadata until each member's relevant closure is settled. A member
layout retains its metadata provenance through an explicit `resolution`
dependency role. It does not depend on unrelated members' resolution.

`javascript_lockfile` writes the proposed native lock only under build
outputs. `js.lockfile` merges the settled member locks deterministically;
conflicting shared entries fail instead of selecting the first completed
branch. An unchanged lock retains its original bytes, including comments.
The merged target also emits `source-proposal.json` with the observed source
SHA256 or explicit absence, output-relative native lock path and proposed
raw-byte BLAKE3 digest. Resolver-generated proposals also carry exact raw-byte
manifest/configuration preimages, observed optional-file absence and shallow
directory membership used for workspace discovery. `source_guards` carries
these records through generated lock targets. A directly declared lock target emits this proposal
when `source` names a package-relative destination; `source_digest` supplies
its observed SHA256, with an empty string meaning absent. Ordinary builds
and cache restoration never write source locks. Apply authorized updates
with `struo edit sources --file PROPOSAL --outputs OUTPUT_ROOT`; `--check`
validates without mutation. Settled read-only queries and affected-test
selection replay recorded graph evidence without executing metadata actions.
Missing or stale evidence returns an incomplete-graph diagnostic instead of
partial test selections.

Update mode currently supports the restricted pnpm v9, npm v3 and Bun text policies above,
and Yarn Classic registry dependencies. pnpm updates reject hook files and configured
hook paths, disabled `autoInstallPeers`, enabled `linkWorkspacePackages` or
`preferWorkspacePackages`, and other unsupported peer/link settings. The checks
cover workspace YAML and `.npmrc`; retained locks with nondefault peer settings
also fail explicitly. INI sections and environment-expanded configuration keys
are unsupported. Hook-file absence is guarded when publishing a proposed lock.
npm rejects peer placement, overrides,
`acceptDependencies`, `devEngines`, bundled packages and unsupported `.npmrc`
options. It does not convert version 2 locks during updates. Optional platform
failure removes the optional package's required ancestor chain; a required
root or workspace edge to that chain still fails. Classic updates reject peers, `resolutions`, flat
mode, `nohoist`, `installConfig`, Yarn configuration overrides, nonregistry sources
and lifecycle builds, including the root `prepublish` hook. Retained pins whose
metadata is unavailable fail explicitly rather than silently upgrade. Unknown
scalar fields and one-level extension maps are retained; deeper lock extensions
fail instead of being discarded. Its `.npmrc` accepts only public registry mappings. Platform
filtering uses selected registry metadata because v1 locks omit OS/CPU conditions.
Berry updates require `packageManager: "yarn@4.19.0"`, `berry_yarn` pointing to
that CLI's JavaScript file, a `node-modules` or `pnpm` linker and compression
level 0. Frozen mode also reads Berry metadata versions 6 and 8 from committed
native ZIP caches. No native resolver serves as an update-mode fallback.

`javascript_build` consumes exactly one `javascript_dependency_set`. Its
provider supplies `javascript_root`, the installation tree, and
`javascript_source_root`, its original workspace-relative package directory
(empty for the workspace root). Source overlays retain their paths relative to
that installation root, including when the consumer lives in another package.
`javascript_tools` contains the package manager's `name`, resolved `executable`,
and versioned `identity`. The built-in
`react_native_dependencies` target provides this contract for a locked
installation, including nested workspace dependencies and lifecycle outputs.
Generated `javascript_node_modules` targets also provide this contract.
Depend on the selected member layout, not the full dependency owner, to
allow unrelated package fetches to overlap the build.
Only `react_native_dependencies` provides React Native and Hermes identities.
`javascript_tools.ignore_workspace` makes standalone pnpm consumers skip
ancestor workspace discovery.
When nonempty, `javascript_tools.staged_launcher` names the executable relative
to the installation tree. Consumers resolve it from their own copy of that
tree. The `version` field selects version-specific invocation and install-state
handling.

The build copies the complete installation and overlays `srcs` and optional `data` before invoking
the package manager with `run`, the required `script`, and optional `args`.
`package_dir` defaults to `.`. Required `outputs` are workspace-relative build
products, exposed as `products`; they must not name the workspace root or
escape it. If `export_products` is set, builds that share the same installation
can depend on the build to stage its products at the same relative paths.
`srcs_exclude` prunes source and data overlays; `ignore_source_symlinks`
keeps those overlays from copying symbolic link targets. `env` declares
non-secret environment values and `node` selects
Node.js. Sources, installed dependencies, arguments, environment, Node.js
version, and package-manager identity participate in the action cache key.
The provider's installation remains immutable while scripts run in private
staging directories. See [React Native](/guide/graph/react-native) for library
and Expo boundaries.
For graph-generated layouts, include the linked workspace manifests and
sources in `srcs`. The provider's `javascript_workspace_bins` lists bin files
made executable in that private staging directory; original source modes
remain unchanged. Resolver-owned `_affected_srcs` paths retain native
manifest/configuration ownership without adding the whole lockfile to each
fetch key. Lockfile changes conservatively select all member test closures;
member manifest changes select their reverse dependency closures.

The React Native library resolver uses Jest's native discovery for its suite
instead of passing declared paths as an allowlist. Its declared inputs still
control cache invalidation and affected selection, even before Jest is installed.

## Loading Project Modules

Project modules are listed from the root manifest:

```toml
[modules]
paths = ["modules/*.star"]
```

Each matched file exports one or more public target kind symbols. Public
symbols are module globals that do not start with `_`. The exported
symbol name becomes the target kind unless the target kind explicitly sets
`kind`.

```python
def _copy_impl(ctx):
    out = declare_output("copied.txt")
    srcs = glob(ctx["srcs"])
    copy_path(
        srcs[0],
        out,
        inputs = srcs,
        identifier = ctx["label"]["id"] + ":copy",
    )
    return {
        "label_id": ctx["label"]["id"],
        "copied_file": out,
    }

copy_generated = target_kind(
    docs = "Copy one declared source file into the target output directory.",
    attrs = [],
    providers = ["copied_file"],
    capabilities = [capability("build", ["default"])],
    impl = _copy_impl,
)
```

## Target Kind Schema

`target_kind(...)` declares the public contract exposed by `struo query schema`
and by [Model Context Protocol](https://modelcontextprotocol.io/) target kind
discovery.

- `kind`: optional override for the target kind used in `struo.toml`.
  When omitted, Struo uses the exported symbol name.
- `docs`: short human-readable target kind description.
- `attrs`: `attr(...)` declarations. Supported types include `string`,
  `bool`, `int`, `float`, `list<string>`, `map<string, string>`,
  `target`, `any`, and nested values used by `select`. Use `any` for
  contract-owned structured data, including nested `map<string, any>` values;
  the contract owner must validate its semantics.
- `deps`: `dep(...)` declarations that name expected providers. An explicitly
  declared role with an empty provider list accepts any existing target.
  Omitting the role does not grant that permission.
- `providers`: provider names this target kind can return.
- `accepts_ready_dependencies`: `False` by default. Set `True` only when
  analysis uses dependency providers as descriptions, without reading their
  generated files or probing whether those files exist. Struo may analyze
  this target before a dependency finishes. Every generated file consumed by
  an action, including deferred expansion, must be declared in its `inputs`.
  Struo waits for those specific outputs before hashing or executing the action.
  Other target kinds retain the complete-dependency analysis barrier. `rule(...)`
  accepts the same option.
- `capabilities`: command surfaces this target kind supports, such as
  `build`, `lint`, `run`, `test`, or `metadata`.
- `tools`: `tool(...)` declarations for workspace tools the implementation
  needs during analysis or execution.
- `examples`: `example(...)` declarations for starter workspaces exposed
  to agents.
- `source_references`: `source_reference(...)` declarations that connect this
  target kind to authoritative external rules, plugins, registry records, or
  build-system concepts.
- `impl`: optional function that declares actions and returns a provider
  record.
- `resolver`: optional function that reads declared text inputs and returns
  synthetic targets before graph validation and scheduling.

Attributes can be configurable unless their schema sets
`configurable = False`. Non-configurable attributes reject `select`
during validation before the implementation runs.
Set `implemented = False` on compatibility attributes that should remain
discoverable but are not available yet. Validation returns
`unimplemented_attr` with an attribute-scoped repair before analysis starts.
Values declared with the `target` type use the same package-relative target
syntax as dependency references. Complete-workspace validation confirms that
each referenced target exists and returns an attribute-scoped repair when it
does not.
Use `allowed_values = ["first", "second"]` on a `string` or `target` attribute
when the schema accepts a fixed set. Validation reports an attribute-scoped
repair before analysis when a manifest supplies another value.
Use `disallowed_values = ["", "reserved"]` when the schema accepts arbitrary
strings except for a small reserved set. Validation ignores surrounding
whitespace when comparing these values and reports an attribute-scoped repair
before analysis.
Use `min_count` and `max_count` on `dep(...)` when a dependency role requires
a bounded number of targets. For example,
`dep("deps", ["application"], min_count = 1, max_count = 1)` requires exactly
one default dependency and reports an attribute-scoped repair before analysis.

## Native Project Discovery Contract

`native_project(...)` lets a module recognize an ecosystem-native integration and
map it to one ordinary seed target. The seed target's resolver emits the
detailed graph through the same typed resolver contract as
manifest-authored targets.

```python
native = native_project(
    name = "native",
    target_kind = "native_workspace",
    target_name = "native",
    docs = "Recognizes a native integration.",
    markers = ["project.native"],
    inputs = ["project.lock", "config/**/*"],
    exclude = ["build"],
    input_exclude = ["build", ".git"],
    manifests = ["project.native", "project.lock", "**/module.native"],
    on_match = "stop",
    max_depth = 16,
    requires_tools = ["native-tool"],
)
```

- `target_kind` names the target kind instantiated by the seed. Schema loading
  rejects a native integration that references an unknown target kind.
- `markers` lists files that must all exist in one directory. The first entry
  drives the bounded scan. A path segment may hold one `*`, such as
  `*.native` or `project.*`, which matches at least one character.
- `marker_exclude` lists file name patterns, in the same one-`*` form, that the
  first marker never matches, such as `*.bak` copies beside `project.*` files.
- `primary_json_pointer` optionally requires an RFC 6901 pointer beginning
  with `/` to resolve to a non-null value in a single-segment primary marker.
  Only regular JSON files up to 1 MiB are read for this check.
- `inputs` adds optional text globs to the seed's resolver inputs. Markers are
  always included.
- `target_name` names the ephemeral seed target. When the first marker is a
  single file name with a `*` and `on_match` is `"descend"`, one `*` in
  `target_name` stands for the text the marker's `*` matched, and each matching
  file seeds its own target: `target_name = "*_app"` with
  `markers = ["project.*"]` seeds `web_app` for `project.web`.
- `exclude` lists directory names skipped during discovery.
- `input_exclude` lists directory names that cannot hold a resolver input, so
  gathering the seed's inputs does not descend into them. This is a different
  question from `exclude`: a vendored dependency directory is excluded from
  discovery, because it is not a project of its own, and yet its manifest is an
  input to the project that vendored it. A build output tree or a version
  control directory is neither, and walking one to look for inputs is the
  largest avoidable cost of loading a large workspace.
- `manifests` lists package-relative globs for files that describe the
  project's structure rather than its implementation, such as package
  manifests, lockfiles, and build settings. It defaults to `markers`.
  `struo query graph-repro` copies these files when it exports a redacted
  reproduction and writes every other file in the project as an empty
  placeholder, skipping the directories `input_exclude` names, so name every file the resolver needs the contents of to
  derive the same graph, and nothing that holds implementation code or
  secrets.
- `export_roots` lists literal package-relative directories to include in a
  graph reproduction even when an ancestor is pruned by `input_exclude`.
  It defaults to `[]`. Use narrow roots for generated graph metadata or
  dependency sources inside an otherwise disposable cache. The same
  `manifests` patterns determine which files retain their contents; other
  files become empty placeholders. Nested `input_exclude` directories remain
  pruned, symbolic links are not followed, and the export's file limit still
  applies. This does not change native discovery or resolver input gathering.
- `on_match = "stop"` keeps the shallowest matching root, which suits native
  workspaces that own nested package manifests. `"descend"` recognizes every
  nested file marker. `"all"` recognizes every matching directory, including
  directory-spanning markers such as `*.xcodeproj/project.pbxproj`.
- `max_depth` bounds discovery.
- `requires_tools` reports executables needed when the seed resolver runs.
- `workspace_markers` optionally lists literal paths, such as `.git`, that
  identify a containing workspace. For configuration-free `build` and `test`
  invocations in a matching native project, Struo uses the nearest ancestor
  containing one of these paths as the filesystem boundary. Only that native
  project family beneath the invocation directory supplies seeds, so unrelated
  native integrations elsewhere in the repository do not block the command.
  Run, lint, and `--all` use the same boundary. Selection requires a marker
  directly in the selected project directory. A child project cannot change a
  repository-root invocation without an explicit target. Package-relative native
  targets select their owning project; sibling native seeds remain selectable.
  Marker files and directories both count. Without a containing marker, the
  invocation directory remains the boundary. Existing `struo.toml` manifests
  take priority. The default is `[]`, preserving ordinary workspace discovery.
- `claimed_by` lists authored target kinds without a resolver that already
  describe the project. An authored target of one of these kinds whose `srcs`
  cover the first marker suppresses the discovered seed. Authored targets whose
  kind has a resolver claim covered markers without being listed.
- `owns_descendants = true` makes a matched workspace root take precedence over
  other native project seeds beside or below it. Use this for a native
  workspace whose checked tree intentionally contains another package format,
  examples, or third-party projects that belong to the outer build.
- `owned_descendant_dirs` lists package-relative directories owned by a native
  project match. Other native project roots in those directories do not
  produce independent seeds. Matches at the same project root are unchanged,
  files remain available as inputs, and authored Struo targets still load.
  The default is `[]`.
- `enclosing_on_demand = true` lets a command run inside a nested project of
  this family reach the enclosing projects of the same family. The command
  still loads and selects only the nested project, and an enclosing or sibling
  project joins the graph only when a loaded target depends on one of its
  generated targets. A project loaded this way adds no default tests. Use it
  when nested projects build against targets their enclosing project owns,
  such as a shared set of locked dependencies. The default is `false`.

### Choosing an entry point

A seed's package can hold several native entry points, such as a workspace file
beside the projects it groups, or demo and tool projects beside the main one. A
resolver picks the one to load with `native_entry_point` when its owner leaves
the entry attribute unset:

```python
def _native_workspace_resolver(ctx):
    entry = ctx["attr"].get("entry") or native_entry_point(
        ctx,
        "native_workspace",
        "entry",
        [
            "*.suite/suite.manifest",
            ["*.proj/build.manifest", "*.proj/build.v2.manifest"],
        ],
    )
    if not entry:
        fail(ctx["label"]["id"] + ": no native entry point found")
    ...
```

`native_entry_point(ctx, kind, attribute, preferences)` checks `preferences` in
order. Each item is a package-relative pattern, or a list of equally preferred
patterns, matched only at the package's top level. The first item that matches
returns the workspace-relative path of the top-level file or directory it
matched; it returns `None` when nothing matches. When that item matches several
entry points, the seed reports a `native_entry_point_ambiguous` diagnostic for
`attribute` instead of loading. It carries one repair per candidate holding the
exact `struo.toml` target, of kind `kind`, that selects it. Other seeds in the
workspace still load.

Detection reads file names only. It does not evaluate executable manifests or
invoke native tools. Loading the graph runs the seed target's resolver through
the normal trusted analysis boundary.

Discovery retains at most 16 mebibytes of match records. Struo stops with an
error if a workspace produces more, rather than allowing repository size to
drive unbounded memory growth. Narrow the workspace include or exclude patterns,
or use `on_match = "stop"` when nested projects belong to one workspace.

Native discovery provides ephemeral seeds in workspace roots that have no explicit Struo
targets. Explicit targets take precedence only in their own package, so an
unrelated root target does not hide native roots elsewhere in a monorepo.
The configured workspace include and exclude patterns still define the
boundary.

Inspect the automatically derived graph through the ordinary query surface:

```sh
struo query workspace
struo query targets
```

Discovery never writes `struo.toml`. Resolver-emitted dependency and product
targets remain derived from the native manifest and lockfile. Model Context
Protocol callers use `struo_query_workspace` and `struo_query_targets`.

## Generated Zig Modules

Zig modules generated by host tools use `zig_generated_library`. Its single
`generator` dependency supplies the `struo_executable` path and runtime files;
`srcs` declares generator inputs, and `args` substitutes `{output}` with the
declared module path. Generation is a cacheable direct invocation. The emitted
`zig_module` carries that output as a source input and preserves ordinary
module dependencies from `deps`, including imports and transitive contexts.
Generators must be deterministic and declare every input they read.

Zig binary and compiled-library kinds accept `emit_docs = false` to omit the
documentation action and its output. The default remains `true`. Test targets
never generate documentation. Zig documentation source archives preserve source
modification times, so generated-source documentation is not byte-reproducible
across fresh runs; omit documentation when checking binary reproducibility.

### Zig package discovery

`zig_dependencies` reads pinned `build.zig.zon` entries in Starlark. Its default
`vendor_dir` is `zig-pkg`; another directory selects the static vendor reader.
`packages` selects direct aliases, including lazy ones, and defaults to eager
direct dependencies. Each pinned source has a `zig_package_source` acquisition
target. A deferred callback reads its verified manifest/build files and emits
module targets, explicit source-producer edges and further requests.

The acquisition action runs native `zig fetch` for exactly one specified source
in an isolated project. Its declared output is `fetch/zig-pkg/<hash>`, and the
action must produce that exact native hash before cache publication. Existing
native trees are acquisition inputs, not proof of verification. Builds and cache
restoration never rewrite the source manifest or workspace package store.
Acquisition uses `copied-inputs` sandboxing so staging symlinks cannot change
native tree hashing; workspace native-store hints use workspace-relative inputs.
The compiler's file digest supplies acquisition identity without a host command,
allowing settled definitions to participate in read-only graph replay.

Generated `zig_package` targets expose complete producer-enumerated sources
through `_source_files` and their dependency-free `metadata` capability.
`_verified_identity` carries the verified hash, or that hash plus a normalized
contained path, separately from physical source paths and producer readiness.
Unverified manual vendor trees retain physical compiler-module identity.
`_module_names` preserves public module selection for lazy alias promotion.
Acquisition identities include source URL and Zig tool identity; mirrors remain
separate acquisitions but equivalent verified module contexts share Zig types.

Independent build consumers must depend on separate selected package closures
to avoid waiting for an aggregate containing every direct dependency.
Each set settles its eager metadata before publishing module edges. Lazy aliases,
including transitive aliases, become available only when that closure already
requires the same package identity. Their unused URLs are not acquired or
validated as new sources. Generated graph targets belong to their dependency set;
equivalent verified compiler modules still share content identity.
Read-only queries and affected-test selection require valid settled graph
evidence, as described in the deferred discovery contract below.

### Zig manifest encoding

The Zig prelude provides `zig_update_manifest(source, edits)` to produce proposed
`build.zig.zon` text without reading or writing files. `edits` maps dependency
aliases to field patches, or to `None` to remove an alias. A patch accepts
`url`, `hash`, `path` and `lazy`; `None` removes an optional field. New URL
dependencies require a nonempty URL and native hash. The caller must acquire
and verify the selected source before supplying its hash; this function does
not resolve URLs or verify content.

Setting `path` removes the old URL and hash. Setting `url` removes the old path.
An omitted `lazy` flag is preserved. Updating an existing URL entry can insert
its missing hash, including the case Zig 0.16's `fetch --save` leaves hashless.
Existing aliases, comments, unknown fields, line endings and unrelated text are
preserved. Added aliases are quoted Zig identifiers and sorted deterministically.

This is an encoding helper for built-in Zig resolver/update code, not a source
update command or a helper imported into custom project modules. Its returned
text must become a declared proposal output. A source transaction must separately
check the prior digest of the exact original bytes before applying it. Builds
and cache restoration must never apply the proposal implicitly.

[`zig_dependency_update`](/reference/prelude/zig_dependency_update) selects aliases
and schedules one uncached `zig_package_probe` per source URL. Each probe runs
native `zig fetch --save=source` for that source only and emits a scratch native
manifest containing its URL and hash, including resolved Git commit URLs. A
deferred callback reads the receipts, verifies explicitly requested hashes,
applies the native field patches and publishes a `zig_manifest_proposal`.
The final target exposes `proposed.zon` and `transaction.json`; source publication
remains a separate explicit operation through `struo edit sources`.

Transaction `reads` bind the original native manifest and exact parsed
configuration preimages, including required observed absences. Missing
configuration provenance fails closed. Workspace-local archives are first copied
to declared outputs; read digests come from the snapshots consumed by Zig.
Update file URLs reject parent components and decoded backslashes rather than
normalizing their spelling into a different source. External origins are
authenticated by the proposed native pin, not workspace read preconditions.
Ordinary builds reject unpinned URL dependencies only when their source branch
is selected, allowing an update target to repair the manifest without compiling
its consumers.

## Dependency Resolver Contract

A target kind resolver owns ecosystem dependency semantics in Starlark,
including version selection, source identity and native-compatible lockfile
encoding. Generic graph actions acquire metadata and immutable sources. A
native tool may evaluate executable manifests or verify a specified source,
but must not silently select dependencies for a completed integration. Existing
native-manager importers are intermediate integrations.

Compiled package outputs must retain compiler-generated resources alongside
static package resources. Restoring a cached package must restore both, without
requiring generated files to remain in the dependency's source checkout. Static
resource staging must not replace directories containing compiler outputs.

The resolver receives a restricted context:

- `ctx["label"]`: package, name, and stable target identifier.
- `ctx["attr"]`: typed owner attributes. `ctx["attrs"]` is an equivalent
  spelling for resolver compatibility.
- `ctx["configuration"]`: normalized target operating system, architecture,
  and ordered selection tokens.
- `ctx["configuration_preimages"]`: workspace-relative `struo.toml` paths
  mapped to SHA-256 digests of the exact bytes parsed during loading, or
  `None` for explicitly observed absence. The entire value is `None` when
  targets were supplied without recorded loading provenance. A missing key
  means unknown, not absent. Use these retained preimages for source-update
  guards; hashing configuration again cannot bind previously parsed attributes.
  Pass the needed preimages through deferred arguments. Loading fails if
  repeated reads disagree or recorded configuration/discovery inputs change.
- `ctx["srcs"]`: declared build source patterns, relative to the owner package
  except for `.struo/` paths, which refer to runtime state at the workspace root.
- `ctx["files"]`: resolver input files decoded as text, keyed by path relative
  to the owner package. Non-empty `resolver_inputs` patterns define this map.
  When the list is empty or omitted, `srcs` is used for compatibility.

Resolver files are limited to 16 mebibytes per file and 64 mebibytes in total
for one target. Use `resolver_inputs` to keep binary, generated, or large build
sources out of this text-only context while retaining them in `srcs` for build
actions. A resolver should consume bounded text such as a manifest, lock file,
or checked-in graph snapshot.

Initial resolution runs while the graph loads and cannot declare actions or
outputs. It may evaluate executable manifests through generic host discovery
primitives, but version selection and lockfile updates remain prelude-owned.
Return metadata-producing targets and deferred callbacks for network discovery
and source acquisition instead of delegating selection to a native manager.
Results must be deterministic for declared files, target attributes, module
source, configuration and recorded discovery inputs. Source updates are explicit
transactions, never implicit effects of loading, building or cache restoration.

The compact return form is a list of target records. The detailed form also
chooses owner roots and adds resolver-owned attributes to the owner:

```python
def _resolve(ctx):
    return {
        "targets": [
            {
                "name": "package-1.2.3",
                "kind": "ecosystem_package",
                "deps": ["./transitive-4.5.6"],
                "dependencies": {
                    "build_deps": ["./build-helper-2.0.0"],
                },
                "srcs": ["third_party/package-1.2.3/src/**"],
                "attrs": {
                    "version": "1.2.3",
                    "content_hash": "...",
                },
            },
        ],
        "roots": ["package-1.2.3"],
        "attrs": {
            "resolution_state": "locked",
        },
    }
```

Each target record accepts only `name`, `kind`, `deps`, `dependencies`, `srcs`,
`visibility`, and `attrs`. Dependency references and exact visibility entries
use the same syntax as a manifest, including `./name` for a target in the owner
package. A bare root name that matches an emitted target is also package-local.
When `roots` is omitted, every emitted target becomes an owner dependency.
The target-set object can return `fallback_targets` with the same target-record
format, but without dependencies or resolver kinds. These are never implicit
owner roots. They are added after ordinary resolution only where no declared
or normally emitted target has the same ID and the graph has capacity. If
multiple fallbacks share an ID, the first in resolution order wins.
Fallback output also has a shared conversion budget. Candidates beyond it are
omitted without blocking ordinary target resolution.
The target-set object can also return `owner_srcs`, literal package-relative paths
to append to the owner after resolution. Use it for inputs discovered during
resolution that should appear in graph fingerprints and changed-path ownership.
Resolver-owned and synthetic attributes must be declared in their target kind
schemas, including internal bookkeeping attributes. A resolver attribute
cannot replace a value declared by the owner target. Expansion stops at
100,000 workspace targets so a recursive resolver cannot grow the graph
without bound.

Built-in native workspace resolvers record first-party test target names in
the non-configurable `_default_test_roots` attribute. Targetless `struo test`
and native command compatibility adapters use that metadata to avoid running
test suites that belong only to resolved dependencies. When a changed file is
owned only by seed targets that declare the attribute, such as a native
manifest no generated target claims, `struo query affected-tests` selects
those first-party tests. A custom resolver can
use the same convention by declaring the attribute as `list<string>` on its
seed target kind and returning the generated test names through `attrs`.
The seed can also return `_workspace_test_inputs`, a non-configurable
`list<string>` of package-relative globs. A matching change selects all its
`_default_test_roots` in addition to tests selected by ordinary input ownership.

A generated target can declare the non-configurable boolean `_default_build`
attribute and set it to `false` to opt out of targetless `struo build`. It
still builds when named, included by `--all`, or needed as a prerequisite.

A target kind can declare the non-configurable boolean
`srcs_respect_gitignore`. When true, `struo query graph-fingerprint` skips
untracked sources matched by `.gitignore` files inside the workspace.
Tracked files and sources matching workspace-relative globs in any target's
non-configurable `srcs_ignore_exceptions` list remain in the fingerprint.
Resolvers can report shared exceptions once on their workspace seed.
Explicit `srcs_exclude` globs still take precedence. These settings do not
change `srcs` globs or path ownership in `affected-tests`.

A resolver can also narrow which changed paths select a generated target's
tests. `struo query affected-tests` matches a target's `srcs` unless the target
sets the non-configurable `_affected_srcs` attribute, a `list<string>` of globs
relative to the target's package; then it matches those instead, still minus
`srcs_exclude`. A path in `srcs` that they leave out selects the target's
tests only when one of the files its `_affected_mentions` globs select, minus
`_affected_mentions_exclude`, names the path or a directory it lies in,
relative to the workspace, to the directory those globs start from, or to a
directory above that one. A search does not enter a directory that
`srcs_exclude` or `_affected_mentions_exclude` removes with a `/**` pattern. Struo searches those files only while
answering the query, so graph loading reads none of them. A path no target
claims this way selects no tests. A seed may set `_affected_srcs = ["**/*"]`
to say that a file none of its generated targets claims, such as a README,
changes none of its tests, as the Nx and Turborepo resolvers do. Such a seed
selects nothing for a file outside its own `srcs` and leaves those files to
other owners, and the nearest-package fallback then skips targets that set
`_affected_srcs`. Use these when `srcs` must cover a whole
directory for staging or input discovery but only some of its files can change
the target's tests. The Cargo resolver sets them for workspace packages.

A resolver can also connect tests to targets they do not build from. The
non-configurable `_affected_deps` attribute, a `list<string>` of target names
written like `deps` entries, makes a changed input of any named target select
this target's tests, followed transitively through further `deps` and
`_affected_deps`. Builds do not wait for those targets. The Nx resolver sets it
to one task of each upstream project, so a change to a project selects the
tests of the projects that depend on it, as `nx affected` does.

The Nx resolver emits `nx_task` for ordinary tasks and `nx_test` for test
suites, and records every first-party test in `_default_test_roots`. Both
kinds carry resolver-owned `executor_graph`, `workspace_outputs`, and
`_affected_deps` attributes.
Live discovery uses Nx's full project-graph API rather than its display graph,
retaining external package nodes required by compiler executors. Plugin actions
consume that canonical graph through Nx's executor API without delegating
scheduling or caching to Nx. `nx_test` publishes `struo_test_info`
and normalized suite results, without case listing, filtering, or sharding.
Workspace inputs conservatively cover shared sources, with declared generated
outputs excluded and declared environment inputs inherited into action hashes.
Dependency output snapshots, including transitive snapshots, are explicit action
inputs so generated content changes invalidate consumers. Test targets also
execute through the build capability when used as prerequisites.

The Turborepo resolver emits `turbo_task` and `turbo_test` from turbo's package
graph and `--dry=json` task graph, records every test in `_default_test_roots`,
and bridges script-less tasks to the runnable tasks behind them. Its actions
declare the package, its internal workspace dependencies, installed packages,
and transitive upstream output snapshots as inputs, and unpack missing upstream
outputs before running. They use no `clean_paths`, `create_dirs`, or stream
redirection, so every remote execution provider accepts them.

A resolver can also return a non-configurable `_display_name` string for the
owner. Generic run reporting uses it as the user-facing label without knowing
which target kind produced it. When absent, reporting uses the target label.

Each ecosystem's Starlark module owns dependency selection, convergence and
native-compatible lock encoding. Native executables may evaluate executable
manifests or acquire and verify an explicitly selected source. Manifest
evaluation must not silently select a different dependency graph. The generic
runtime does not parse ecosystem manifests or impose one version-selection
algorithm. Existing importers that delegate solving to native managers are
intermediate integrations.

See [Ecosystems: Import Locked Third-Party Graphs](/guide/graph/ecosystems#import-locked-third-party-graphs)
for the shared update, source-materialization, query, and first-party consumer
workflow.

### Deferred graph discovery (experimental)

Deferred discovery is experimental. Builds persist settled definitions with
their loading evidence, producer source digests and observed inputs. Read-only
queries and affected-test selection reuse that graph only while the evidence
still holds, without running metadata actions or contacting their origins.
Uncached producers, inherited metadata environments and observed host commands
cannot provide read-only replay evidence.
Graph inspection and test selection reject unresolved promises with a
`deferred_graph_incomplete` diagnostic rather than presenting a partial graph
as complete. A cold or invalidated graph must first be settled by a build.

A resolver may return `deferred` alongside `targets` and `roots`:

```python
defer_graph(
    key = "discover-package",
    after = ["./package-metadata"],
    implementation = "expand_package",
    promises = {"package": "package_library"},
    args = {"selected_version": "1.2.3"},
    read = {"./package-metadata": ["manifest.json"]},
)
```

The callback must be an exported function. `promises` maps package-local target
names to known target kinds, preserving their provider contracts while their
definitions are pending. Only reachable requests execute, after their declared
producers complete. Independent ready consumers need not wait for unrelated
metadata producers.

Optional `build_deps` maps promised local names to committed build-dependency
references, for example `{"package": ["./selected-library"]}`. Building that
promise also schedules those dependencies, even before its definition is ready.
Unlike `after`, these edges do not delay the callback. They do not provide
callback inputs or add definition provenance. Definition-only discovery ignores
them. Only the requested promises contribute build demand; other promises in
the same request do not make their children reachable. Each final definition
must retain its committed dependencies as ordinary dependency edges, and each
continuation must preserve them in `build_deps`. Do not declare speculative or
optional dependencies before selection has committed to building them.
References must identify already declared targets or typed deferred promises;
they do not trigger discovery of otherwise unloaded native packages.

Optional `selectors` maps literal package-local target-name prefixes to typed
promise names in the same request, for example `{"generated_": "./ready"}`.
An explicit unknown target with a matching prefix discovers only that anchor's
convergence chain, then looks up the requested target. The chain must publish
the target before fulfilling its anchor. Existing exact targets take precedence;
unclaimed targets fail without trying unrelated owners. Overlapping claims with
different owners or anchors fail before discovery executes. Queries never run
discovery. Prefixes and anchors are nonempty single target-name segments;
optional leading `./` is normalized away. Each request allows 64 mappings,
1,024 bytes per prefix or anchor, and 16 KiB of mapping text combined. The
lookup catalog allows 1,024 distinct package/prefix claims.

The callback receives `args`, canonical `after` references, owner `label`,
`configuration`, `execution`, producer `outputs` and output `digests`.
`ctx["inputs"][producer]` is a sorted list of output records, each containing
`output`, `kind` (`"file"` or `"tree"`), sorted `entries`, and `files`.
The kind distinguishes a standalone file from a tree with a same-named entry.
Entry names and selected UTF-8 file
keys are relative to that output root; a single-file output uses its basename.
`read` globs select file contents, while enumeration includes unselected leaf
paths. Empty directories are not entries. Producer namespaces prevent equal
filenames from overwriting each other. Reads reject symlink roots, escaping
links and selected nonregular files. Limits are 16 MiB per selected file,
64 MiB of selected contents, 100,000 filesystem entries and 16 MiB of path
metadata per callback. Enumeration admits paths before queueing them, and
callback execution reserves memory for input conversion.

A callback returns `{ "targets": [...], "deferred": [...] }`. It cannot change
owner roots or attributes, declare actions, or run host processes. Return a
metadata-producing target when more execution is needed. A continuation may
forward the same typed promises with a new key. Identical completed requests
reuse their definitions; conflicting same-key requests fail. Each build session
has a graph budget of 1,024 total expansion requests, counting completed and
in-flight requests across independent branches and convergence continuations.
This is not a recursion-depth limit or a per-package allowance. One request may
fulfill multiple promises. A separate limit permits at most 100,000 graph
targets. Emitted definitions are validated before publication.

Callback results are memoized against their explicit inputs and observed host
reads. Reuse revalidates those observations, including file contents and
directory entries. Persisted graph replay separately validates the complete
loading and producer evidence. Metadata provenance survives continuation rounds
even when final targets do not expose metadata producers as provider dependencies.

Convergence belongs in the prelude. Merge all relevant constraints, aliases and
feature requests before publishing final compilation targets. Key deduplication
does not solve versions, merge traits, or make provisional backtracking choices
safe to compile. Ordinary cacheable commands have indefinite keyed reuse;
`cacheable = False` bypasses it. Use `fetch_response` for explicit metadata
refresh identities, retained observations and cache-only acquisition. It does
not perform conditional HTTP revalidation or interpret registry trust policies.

### Explicit source publication

A resolver can produce proposed native lock bytes and a JSON transaction as
ordinary declared outputs. No special proposal constructor is required. Emit
the encoded JSON document with `write_path`:

```json
{
  "reads": [{"path": "manifest.json", "expected": {"kind": "sha256", "digest": "<raw-byte SHA-256>"}}],
  "directories": [{"path": "", "entries": ["manifest.json", "native.lock"], "exclude": [".struo"]}],
  "updates": [{
    "destination": "native.lock",
    "expected": {"kind": "sha256", "digest": "<original raw-byte SHA-256>"},
    "change": {"kind": "output", "path": "proposed.lock", "digest": "<proposed raw-byte BLAKE3>"}
  }]
}
```

Use `expected = {"kind": "absent"}` only for observed absence and
`change = {"kind": "delete"}` for explicit deletion. Output paths are relative
to a separately supplied output root. Capture all semantic input guards from
the same snapshot used for selection. Hash original `ctx["files"]` text with
`content_digest(text, "sha256")`, before decoding or rewriting it; use retained
`configuration_preimages` for parsed workspace configuration. A fresh host hash
cannot establish what an earlier parser consumed. Directory guards contain
sorted shallow membership, not recursive globs. Declare every traversed
directory, and exclude runtime state explicitly.
For permission-sensitive inputs, include `mode` on a present-file read guard,
captured from the same snapshot with `host_file_mode`. It is the exact POSIX
permission bits, including special bits, in the range 0 through 4095. Absent-file
guards cannot carry a mode; differing duplicate guards are rejected. Omission
keeps the byte-only contract. These guards do not capture ownership or ACLs.
Directory guards also accept optional `mode`, captured with `host_path_mode`
from the traversed directory. The same permission-bit bounds and duplicate
consistency rules apply. Publication checks membership and mode through the
opened directory, both before staging and before source replacement.

Apply with `struo edit sources --file proposal.json --outputs <output-root>`;
add `--check` for a read-only preflight. Builds, queries and cache restoration
never publish source changes implicitly. Publication validates every output and
preimage before mutation, serializes cooperating writers and retains a durable
recovery journal. `struo edit recover-sources` recovers interrupted publication
without overwriting externally changed files. This is recoverable publication,
not a multi-file atomic rename: readers can observe intermediate states, and
noncooperating writers must be quiescent during mutation. Symlinks, hard-linked
destinations, missing parents and cross-filesystem publication fail closed.
Transactions are limited to 512 KiB of encoded JSON and require Linux or macOS.

## Tool Requirements

`tool(name, executables = [])` adds a tool requirement to the target kind
schema and to every loaded graph target of that kind. `name` matches a key in
the workspace `mise.toml`. `executables` lists the commands the target kind may
invoke and defaults to the tool name.

```python
rust_binary = target_kind(
    docs = "Builds a Rust executable.",
    tools = [tool("rust", executables = ["rustc", "cargo"])],
    capabilities = [capability("build", ["binary"])],
    impl = _rust_binary_impl,
)
```

The requirements are returned by `struo query schema` and `struo query targets`,
so scheduling can collect the complete tool set as soon as the graph is
loaded. Script targets derive the same requirement from their declared
runtime.

Struo carries a fixed mise version with each release. On first use it downloads
the matching mise release binary, verifies its published checksum, and stores
it in Struo's data directory. A developer-installed mise is never required.
When a graph build session starts, Struo resolves declared executable names from
the workspace tool environment and attempts installation when a tool is not
ready. If workspace resolution fails, an available host executable can be used
instead. Mise shims are not treated as concrete tool executables, so a shim
cannot silently route an action back through a developer's global configuration.
Command actions and scripts then run through `mise exec` with implicit
installation disabled. Struo authorizes the selected workspace configuration for
these managed invocations while keeping user-global mise configuration isolated.

## Starter Examples

`examples` points at runnable starter bundles for a target kind. Each declaration
provides the example slug, title, selection hint, and package-relative path. The
bundle itself is a real workspace directory with manifests and sources.
Use examples when a caller should be able to discover the target kind, choose a
starter by intent, and materialize a working target without reading
prose docs.

`example(slug, name, use_when, path = None)` defaults `path` to
`examples/<slug>`. Paths are resolved relative to the module package,
validated during schema loading, and loaded only when a caller requests
that specific example.

```python
apple_library = target_kind(
    docs = "Compiles Swift, Objective-C, C, and C++ sources into a linkable Apple module.",
    attrs = [
        attr("platform", "string", required = True, docs = "Apple platform"),
    ],
    providers = ["apple_linkable", "apple_module"],
    capabilities = [capability("build", ["default"])],
    examples = [
        example(
            "apple-library-minimal",
            name = "Minimal Apple library",
            use_when = "You want a small Swift static library.",
        ),
        example(
            "apple-library-with-objc",
            name = "Apple library with mixed Swift and Objective-C",
            use_when = "Your Swift interface calls into Objective-C sources.",
        ),
    ],
    impl = _apple_library_impl,
)
```

`struo query target-kinds` lists the available target kinds with their starter
example slugs. Use `struo query schema <kind> --format json` for the full
target kind contract and lightweight example descriptors:

```sh
struo query schema apple_library --format json
```

```json
{
  "kind": "apple_library",
  "examples": [
    {
      "slug": "apple-library-minimal",
      "name": "Minimal Apple library",
      "use_when": "Start a small Apple library target."
    }
  ]
}
```

Agents should use `use_when` to pick the closest starter, then materialize it
without copying file payloads through model context:

```sh
struo edit materialize-example apple_library apple-library-minimal
```

Fetch the file bundle only when the caller needs to inspect or adapt it:

```sh
struo query example apple_library apple-library-minimal --format json
```

```json
{
  "slug": "apple-library-minimal",
  "name": "Minimal Apple library",
  "use_when": "Start a small Apple library target.",
  "files": [
    {
      "path": "apps/Hello/struo.toml",
      "contents": "[[target]]\nname = \"Hello\"\nkind = \"apple_library\"\n..."
    }
  ]
}
```

Text files use `contents`. Binary files use `contents_base64` so direct
materialization preserves their exact bytes.

[Model Context Protocol](https://modelcontextprotocol.io/) callers use
`struo_list_target_kinds` and `struo_query_schema` for discovery, then
`struo_materialize_example` for direct setup or `struo_query_example` to inspect
the file bundle. Repository contributors can run
`mise run examples:verify-portable` to materialize and execute the portable
starter set.

## External Rule Assimilation

A project module can reproduce the useful portion of a rule or plugin that
Struo has never seen before. The coding harness owns the translation and keeps
it with the project. Struo supplies the typed schema, validation, generic action
primitives, execution, cache, and evidence surfaces.

Start by fetching the authoritative source:

```sh
struo query external-source https://example.com/rules/write_file.star --format json
```

The fetch accepts public HTTPS text, does not follow redirects, and returns at
most the requested byte limit. Its digest lets the harness remember which
upstream content it interpreted. Use a final raw source, registry, or
documentation address instead of an unbounded repository page.

Query the authoring contract instead of assuming that a remembered primitive
signature is still current:

```sh
struo query module-contract --format json
```

The result contains the declaration helper source, schema invariants,
implementation context, analysis primitives, action primitives, maintenance
invariants, module registration, and runnable starters. For test modules it
also returns a matching target table and an exact normalized result example.
Attribute defaults in schemas are descriptive strings and do not insert
runtime values. An implementation uses `ctx["attr"].get(...)` when an optional
attribute needs a fallback. After writing the project module, validate it in
isolation:

```sh
struo query validate-module modules/generated_text.star --format json
```

Attach the upstream relationship to the local target kind:

```python
generated_text = target_kind(
    docs = "Generates one text file from declared lines.",
    attrs = [
        attr("output", "string", required = True, configurable = False),
        attr("lines", "list<string>", required = True),
    ],
    providers = ["generated_file"],
    capabilities = [capability("build", ["default"])],
    source_references = [
        source_reference(
            "Example Build",
            "write_file",
            "https://example.com/rules/write_file.star",
            "Replicate the requested generated-file node and no unrelated graph nodes.",
            content_digest = "digest returned by struo_fetch_external_source",
        ),
    ],
    impl = _generated_text_impl,
)
```

`source_reference(...)` is descriptive metadata, not executable trust. It is
returned by target kind discovery so a future maintenance pass can refetch the
source, compare its digest, and decide whether the local translation needs an
update. Set `content_digest` only after a complete, untruncated fetch. Omit it
for documentation-only references.

Translate only the dependency closure necessary for the user's requested
capability. Keep everything else in the source build. Invoke tools directly
with argument lists, declare inputs and outputs, and use portable setup
primitives instead of hiding graph work in a shell command. Then validate the
module, target tables, and complete workspace before executing the capability
and checking fresh evidence.

## Implementation Context

An implementation receives `ctx` with generic graph data:

- `ctx["label"]`: `package`, `name`, and stable `id`.
- `ctx["attr"]`: typed attributes after manifest parsing.
- `ctx["srcs"]`: raw source patterns from the target.
- `ctx["deps"]`: provider records returned by analyzed dependencies.
- `ctx["deps_by_role"]`: provider records grouped by the dependency roles
  declared in the target kind schema. The `deps` entry contains the same
  providers as `ctx["deps"]`.
- `ctx["build_dir"]`: workspace-relative output directory for the
  target.
- `ctx["scratch_dir"]`: workspace-relative scratch directory for
  action-private helper files that are materialized before an action
  runs but are not durable target outputs.
- `ctx["capability"]`: active capability being analyzed.
- `ctx["run"]`: run request options. `ctx["run"]["visible"]` is true when
  the caller requested a visible runtime interface. `ctx["run"]["args"]`
  contains caller arguments for the run capability and is empty for other
  capabilities. Their interpretation is target-kind-specific.
- `ctx["test"]`: test request options. `ctx["test"]["filters"]` contains
  stable semantic unit identifiers selected for this test execution. Target
  kinds that declare case filtering translate these identifiers into native
  runner arguments. `ctx["test"]["batch_id"]` is a stable batch identifier
  during automatically scheduled execution and is `None` for a normal
  whole-target execution.

The implementation returns a dictionary of provider fields. Downstream
target kinds should read provider fields from `ctx["deps"]` or
`ctx["deps_by_role"]` instead of inspecting target identities.

Each dependency occurrence has its own mutable provider lists and dictionaries,
including nested containers. You can mutate them without affecting another
consumer, another occurrence of the dependency, or a different dependency role.
Within one invocation, `ctx["deps"]` and `ctx["deps_by_role"]["deps"]` share the
same providers. Struo reuses immutable provider values across consumers and
resolves transitive-set references in the consuming workspace.

### Selected execution context

`ctx["execution"]` and `execution_context()` expose the same selected
execution binding dictionary, or `None` when no binding is selected.
The global also returns `None` outside active analysis, including schema
evaluation. Both surfaces are available in resolver callbacks and deferred
action planners.

The dictionary contains `provider` and, when configured, `executor`,
`environment`, `account`, `project`, and `properties`. Empty properties and
unset optional fields are omitted. Properties are generic JSON data owned
and validated by target kinds, not interpreted by Struo. Configure them in
`[infrastructure.execution.properties]`. An explicit compute selection
receives those properties only if its provider matches the configured
execution provider. Execution properties participate in analysis,
configuration, and command identities as part of the selected binding.

The selected execution context describes where declared commands will run,
not the coordinator. `host_os()` and `host_arch()` still describe the real
coordinator, and `host_*` discovery still runs there. A target kind declaring
commands for another environment should use its execution properties rather
than coordinator tool paths.

Rust target kinds declare every file matched by `srcs` as a compiler action
input, including non-Rust files embedded at compile time. `compile_data` adds
compile-time files outside those source patterns. Source-file presentation
remains limited to Rust sources.

Local Rust compiler actions reserve an estimated 512 MiB each from the shared
resource pool. Local build scripts reserve 512 MiB per declared job, so a native
build script with four jobs reserves four CPU slots and 2 GiB. These are
admission estimates, not per-process memory limits. `--memory-limit` sets
the command's total memory budget. Provider-backed Rust actions retain a
2 GiB allocation because isolated workers may enforce it as a hard limit.

Cargo seeds expose `build_script_sources`, a map from an external consumer
package selector to sibling destination paths and locked package source files.
The built-in resolver emits `_cargo_build_script_sources` output-to-host-file
mappings and an isolated materialized package root. Analysis snapshots each
mapped file with `materialize_host_file` and includes it in the build-script
action inputs. These are source dependencies, not compiled provider edges.
The mapping set identifies the layout, preventing obsolete sibling files from
remaining beside the active package after a declaration changes.
Destination overlap and the reserved package root are checked case-insensitively.
Destination components admit only ASCII letters, digits, `._-`, with no trailing
dots or Windows device basenames; source filenames retain Unicode support.
Consumer and provider selectors must uniquely match Cargo.lock; an active
consumer's provider must also be present in selected metadata. Mappings for
consumers absent from both selected host and target metadata are inactive. The lock inventory is
passed internally without changing metadata snapshot provenance requirements.
See [sibling package sources](/guide/graph/rust/#build-scripts-that-read-sibling-packages)
for the public manifest contract and path restrictions.

A resolver or implementation reports an actionable failure by calling `fail` with the text
`struo.diagnostic.v1 ` followed by one JSON object holding `code`, `message`,
and optionally `attribute` and `repairs`. The engine attaches the target and
returns a structured diagnostic with those fields, so agents receive the same
`code`, `attribute`, and `repairs` shape as schema validation. Any other
failure text is reported as a generic analysis failure. Actionable resolver
diagnostics stay attached to the resolver owner rather than preventing unrelated
targets from loading. Selecting that owner or a dependent target still fails with
the diagnostic and its repairs. Unexpected resolver evaluation failures remain
fatal to graph loading.

When an artifact has different link-time and runtime dependency closures,
publish those closures as separate provider fields. Do not flatten them into
one transitive list. Runtime bundle records should retain the owning target,
bundle path, module name, and complete file outputs so final packaging actions
can de-duplicate, materialize, and sign the closure without rediscovering the
graph.

## Host Globals

Target kind implementations can use these generic primitives:

Modules are trusted analysis code. `host_command` executes on the host while
the graph is loading, so load modules only from trusted sources and reserve it
for deterministic discovery. It must not mutate workspace sources or the build
output tree, and resolver scratch state belongs only under `.struo/tmp`. Prefer
declared lock files and checked-in graph snapshots when a package manager can
supply them. Build work and source fetching belong in explicit actions or a
separate update workflow.

- `host_arch()` and `host_os()` return normalized host identifiers.
- `host_env(name)` returns one host environment variable, or an empty
  string when it is unset.
- `host_environment_sha256()` returns and observes a digest of the complete
  inherited environment without persisting its names or values. Call it before
  discovery commands whose answers depend on undeclared inherited variables.
  Any environment change invalidates that observation, including changes to
  variables the command does not use. Outside active analysis it returns `""`.
- `analysis_warning(message)` emits a non-fatal warning to standard error during
  active analysis. Warnings are not replayed from cached analysis.
- `workspace_root()` returns the absolute workspace root.
- `host_which(name)` resolves an executable on `PATH`.
- `host_path_executable(name, cwd = None)` searches only the process `PATH`,
  ignoring configured tool overrides. `name` must be a bare file name. Relative
  and empty `PATH` entries are checked relative to the absolute `cwd`, defaulting
  to the workspace root. The first matching candidate is returned lexically,
  even when relative; the function never skips it to prefer a later absolute
  path. A miss returns `""`. Only regular files with effective executable access
  qualify; access-check errors fail closed without a mode-bit fallback. This
  primitive requires POSIX access checks and UTF-8 candidate paths; unsupported
  platforms fail evaluation and cannot validate stored observations. Observations re-run
  this search, including previously missing and newly earlier candidates.
- `host_command(argv, env = {}, cwd = None, merge_stderr = False, check = True, max_output_bytes = None, read_only_workspace = False, allow_network_bind = False)`
  runs a discovery command and returns standard output. A non-zero exit status
  fails analysis unless `check = False`, which returns the captured output
  for idempotent setup that a later probe verifies. Arguments, environment
  values, the working directory, stream merging, `check`, and the output limit
  participate in the command-scoped cache key. When set, `cwd` must be an
  absolute path, normally derived from `workspace_root()`. Standard input is
  closed: discovery must not prompt or consume the caller's input. The
  command has a five-minute execution deadline. On Unix, remaining members of
  its process group are killed before output is read, including helpers whose
  parent has exited. Helpers that create a new session or process group are
  outside this cleanup boundary; on other platforms only the direct child is
  supervised. Discovery commands must not launch detached processes. The
  captured output is limited to 16 mebibytes by default. Pass
  `max_output_bytes` to raise that bound for a command whose answer is
  inherently large, such as a build system's dependency-closure action graph;
  the bound applies while capturing each stream and to the merged result,
  and is recorded with the observation so later validation re-runs the
  command under the same limit.
  With `read_only_workspace = True`, the executable must be an absolute path
  (resolve it with `host_which`). The command reads original host paths but can
  write only a fresh private scratch directory, with network denied and no
  unconfined fallback. Only explicitly supplied environment variables are passed;
  `TMPDIR`, `TMP` and `TEMP` point to scratch, and `HOME` defaults there unless
  supplied. Scratch is removed after supervised process-group cleanup. Output
  uses bounded pipes rather than inherited writable files. This mode never
  memoizes output and marks analysis observations incomplete, so it cannot
  establish persistent graph or affected-query replay authority. Deferred
  callbacks still cannot launch host processes.
  `allow_network_bind = True` requires this confined mode and permits IP socket
  creation and binding without granting connections, listening or traffic.
  macOS adds only the Seatbelt bind permission; Linux retains an isolated network
  namespace and filters traffic and delegation syscalls. The inherited-descriptor
  sweep remains essential, since a preexisting listening socket can otherwise
  bypass a bind restriction. This option does not relax source-write confinement,
  change action policy, or establish replay authority.
- `host_with_lock(name, callback)` is available only to graph resolvers. It runs a zero-argument callback while holding
  a workspace-local, cross-process lock. Use the same name for all readers
  and writers of a shared discovery directory. Return values and failures
  come from the callback. Calls cannot be nested, even with different names.
- `host_cached_command(argv, inputs, env = {}, cwd = None, check = True, identity = None, files = {})` persists successful
  discovery output across graph loads. `inputs` is the complete list of absolute
  input file paths; use a recorded walk or glob to track added and removed files.
  The executable contents, input contents, effective working directory, explicit
  environment and a digest of the inherited environment select the answer. The
  working directory defaults to the workspace root; explicit paths must be absolute.
  An optional opaque `identity` string supplements the persistent cache key for
  caller-recorded facts such as absent files and directory membership. It does not
  record observations itself: derive it using observed host reads so graph replay
  also revalidates those facts. Changing it replaces the same command slot.
  Environment values are not written to the cache. The caller must declare every
  file the command reads and must not use this primitive for commands with side
  effects. The same execution deadline and process cleanup apply as for
  `host_command`. Output is bounded to 16 mebibytes. Failures are never persisted.
  With `check = False`, a non-zero exit returns standard output without saving it.
  That analysis is also ineligible for graph replay, so a temporary failure
  cannot freeze an incomplete graph in the resolution cache.
  Records are replaced atomically and there is one slot per command configuration,
  rather than one slot per source edit.
  `files` maps canonical relative paths to UTF-8 contents, with at most 4096 files
  and 16 MiB of combined names and contents. Before a cache miss launches, these
  files are materialized under a private temporary root. Only explicitly supplied
  environment values replace `{{struo.command_files}}` with that root; `HOME` is
  not changed implicitly. Names and contents select the cached answer, not the
  random root. Setup errors prevent launch, and cleanup follows supervised process
  completion even on failure. Returned temporary paths are not durable artifacts.
  This setup does not confine the command or discover its semantic inputs.
  Executable and input contents are freshly checked before reuse; changed inputs
  during execution prevent publication. These checks are not an atomic snapshot
  against concurrent filesystem namespace changes.
- `host_git_checkout(url, revision, path, cache_root)` acquires a pinned Git
  commit using a shared bare repository under an absolute cache root. `revision`
  must be a full hexadecimal commit ID. `path` is an absolute workspace-local
  checkout path; its directory name and repository origin remain unchanged by
  reuse. Locks serialize updates to each shared repository and destination,
  while staging directories prevent failed initial acquisitions from publishing
  partial repositories or checkouts. Initial acquisition is a full mirror, so
  servers need not support shallow clients. Missing commits use a depth-one
  fetch, then an ordinary fetch if needed. Existing commits require no fetch.
  Each selected commit is retained by a cache ref so other worktrees cannot
  discard its objects. Checkout objects reference the shared repository, which
  must remain available while those checkouts are in use. A checkout belonging
  to a different URL fails with repair guidance rather than changing repositories
  silently. Git arguments and stderr are omitted from failures to avoid exposing
  URL credentials. This primitive returns `None` and records the detached HEAD.
  Inherited Git repository-location variables are cleared so they cannot redirect
  an acquisition into the caller's own checkout.
- `host_git_checkouts(repositories, cache_root)` acquires a list of
  `{"url": ..., "revision": ..., "path": ...}` records using the same contract
  as `host_git_checkout`. Destinations must be distinct and non-overlapping.
  Independent repositories run concurrently, with each acquisition reserving the
  default CPU and memory estimate from the command's shared resource pool.
  `--memory-limit` and `--cpu-limit` bound acquisition as well as execution.
  Updates to a shared repository still serialize under its lock. All workers
  finish before the call returns, including on failure; errors are reported in
  input order. The call returns `None` and records every detached HEAD on success.
- `host_symlink_target(path)` returns where a host symbolic link points, as
  written, or an empty string when the path is not a link. A planner uses it to
  declare the files a linked input depends on. Non-UTF-8 link targets are
  rejected rather than converted to different paths.
- `host_file_size(path)` returns the size in bytes of a host file, which a
  deferred planner uses to describe an artifact produced by an earlier action.
- `host_file_exists(path)` checks whether a host path is currently a
  file.
- `host_path_exists(path)` checks whether a host path currently exists,
  including directories and symbolic links. Use it when a resolver probes a
  source tree rather than reads a regular file.
- `host_path_canonicalize(path)` returns the UTF-8 canonical spelling of an
  existing absolute host file or directory. Filesystem resolution follows each
  symbolic link before processing subsequent parent components, rather than
  normalizing the path lexically. Missing paths and non-UTF-8 results fail.
  The original and resolved paths are observed, and replay rechecks the result.
- `host_path_is_within(path, root)` canonicalizes two existing host paths and
  reports whether the first is contained by the second. Symbolic links are
  resolved before the containment check.
- `host_file_read(path)` reads a host file as
  [Unicode Transformation Format, 8-bit (UTF-8)](https://www.unicode.org/faq/utf_bom.html#UTF8)
  text. Analysis rejects files larger than 16 mebibytes.
- `host_file_mode(path)` returns the POSIX permission bits of a regular host
  file, including special bits, and records its mode for replay. Non-Unix hosts
  and nonregular files fail. It does not capture ownership or ACL contents.
- `host_path_mode(path)` does the same for a regular file or directory, recording
  both permission bits and whether the path was a directory. Replacing one type
  with the other invalidates replay even when permission bits remain unchanged.
- `host_file_cms_content(path)` reads a host file holding a
  [Cryptographic Message Syntax (CMS)](https://www.rfc-editor.org/rfc/rfc5652)
  `SignedData` message in DER or BER encoding and returns its encapsulated
  content as UTF-8 text. The signature is not verified, so treat the content
  as a description to validate rather than as trusted data. The 16 mebibyte
  file limit applies.
- `host_file_sha256(path)` returns a host file's
  [Secure Hash Algorithm 256-bit](https://csrc.nist.gov/pubs/fips/180-4/upd1/final)
  digest as lowercase hexadecimal text.
- `host_file_contains(path, needle)` checks host file text content and applies
  the same 16 mebibyte file limit.
- `glob_matches(pattern, path)` matches a supplied path string without reading
  the filesystem. It uses the same case-sensitive rules as `glob`: `*` and `?`
  do not cross path separators, `**` may, and leading dots need no special escape.
  Invalid patterns fail evaluation. It does not enumerate or observe directories.
- `glob_components(pattern)` splits a validated glob into path components without
  reading the filesystem. Separators inside character classes remain part of the
  class, including classes with a literal leading `]` or a leading `!`. Leading,
  trailing and repeated separators preserve empty components. Separator rules
  follow the host platform, matching `glob`.
- `glob(patterns, exclude = [], *, symlinks = None, ignore_files = [], ignore_symlinks = False)` expands patterns under the active package,
  omits matches selected by package-relative exclude patterns, and returns
  sorted workspace-relative file paths. Runtime directories named `.struo` are
  omitted unless a root-package pattern explicitly starts with `.struo/`;
  adding that pattern does not widen other patterns. The optional keyword-only
  `symlinks = "reject"` rejects selected symbolic links and paths whose
  workspace-relative ancestors are symbolic links, including dangling links
  that ordinary expansion would omit. Excluded and unmatched links do not fail
  selection. The policy and ancestor observations participate in memoization
  and replay validation. Omitting the option preserves ordinary expansion.
  Rejecting symbolic links cannot be combined with `ignore_files` or
  `ignore_symlinks = True`.
  `ignore_files`
  names ignore files, such as `.gitignore`, whose rules also remove matches the
  way Git applies them: each file covers the directory it sits in, a nearer
  file overrides a farther one, and nothing under an excluded directory is
  included again. Only files inside the workspace count, never global or
  per-clone excludes, so two checkouts agree. Editing one of those files
  invalidates the analysis that used the glob. `ignore_symlinks` additionally
  omits symbolic-link matches rather than returning their logical paths.
- `walk_files(root, excluded_paths = [], excluded_names = [], include_empty_directories = False)`
  walks a package-relative directory and returns sorted workspace-relative file
  and symbolic-link paths. Exact root-relative exclusions and file names prune
  whole trees before traversal. With `include_empty_directories = True`, every
  directory with no remaining entries is returned as well, so a consumer that
  copies the tree keeps it.
- `walk_symlinks(root, excluded_paths = [], excluded_names = [])` walks a
  package-relative directory and returns one string per symbolic link, the
  link's workspace path and its target joined by a NUL character. It follows
  no link, so a planner learns every link and destination with one walk.
- `walk_workspace_files(root, excluded_paths = [], excluded_names = [])` walks
  a workspace-relative directory without following symbolic links. Use it
  when a resolver must inspect a path shared by targets in different packages
  or explicitly snapshot a symbolic link whose destination is host managed.

Struo reserves names beginning with `.struo-scratch-` for disposable runtime
state. Globs and directory walks omit these entries and their descendants.
A walk rooted inside one of these directories returns an empty list.

- `declare_output(name)` reserves an output under the target build
  directory.
- `execution_path(path)` returns a stable command value for a
  workspace-relative path. Struo resolves it against the local, sandbox, or
  remote execution root immediately before launching the process. Use it for
  tools that require absolute paths without embedding a host workspace path in
  the action digest.
- `execution_tool(path, resolve, suffix = "")` binds an analysis-host
  executable to a tool on a locked, prepared worker. `resolve` is a direct
  argument vector run in the worker's locked environment; its stdout must be
  one absolute path. Struo appends the optional relative `suffix` and verifies
  that executable's SHA-256 against `path` before launching the action. A
  missing or different tool fails the action instead of silently selecting
  another version. Local execution and execution without a worker pool retain
  `path`. Bindings may appear inside `argv` and `env` values, including inline
  shell arguments, but not in generated files or response files. Toolchain
  probing remains on the analysis host; keep its versions aligned with the
  worker's lockfile. Prepared Sprites workers support this resolution.
- `cmd_args(args, use_arg_file = None, format = None, before_each = None)`
  creates a structured command-line fragment. `args` is a transitive set or a
  list of strings and transitive sets; each set contributes its items in
  place. `format` rewrites each item and must contain exactly one `{}`
  placeholder, as in `format = "-D{}"`. `before_each` adds a separate argument
  before each item, as in `before_each = "-I"`. When
  `use_arg_file` is set, it is a dictionary with `path` plus optional
  `format` and `arg_format`. The supported `format` value is
  `line-delimited`, which writes one argument per line without shell
  escaping. The caller chooses `path`; use `ctx["scratch_dir"]`
  for action-private helper files and `declare_output` for durable
  target outputs. `arg_format` defaults to `@{}` and must contain
  exactly one `{}` placeholder. Arguments retain shared set references and
  formatting until consumed, including arguments written to response files.
  Repeated fragments, duplicate list entries, and empty arguments retain their
  execution order. Line-delimited files still reject arguments containing a
  newline, including newlines introduced by formatting or `before_each`.
- `run_action(...)` records a command action for Struo to execute. Its optional keyword-only `history` reports a producer-owned logical identity for cross-run history, independently of execution and cache identity.
- `action_history_key(namespace, components)` creates a bounded opaque descriptor for `run_action(history = ...)`. Use a versioned ASCII namespace (1–64 bytes) and 1–8 string components (2048 bytes total, no controls). Components are encoded as a canonical JSON array and SHA-256 hashed. Choose a stable owner, native operation and structural output variant; never use run IDs, action indices, cache digests, source revisions, display labels, absolute paths or credentials. Invalid optional metadata is omitted without failing analysis. Deferred children need their own explicit keys, while cached outcomes retain recorded keys. Older actions stay ungrouped.

Built-in history currently covers Rust compilation/build scripts/test-runner compilation, Go compilation, Kotlin native/JVM/test compilation, Zig compilation and delegated CMake builds. Other actions still have occurrence details but do not claim cross-run equivalence. Rust registry/git dependencies use resolver-directory, resolver logical label and source identity without revision/requested-ref or userinfo, package and native target names, a Cargo-compatible version bucket, phase, output triple, host-tool role and mobile variant/consumer. Crates.io index protocols normalize to one origin. Stable `1.x` versions share a bucket, `0.x` versions use the minor range, and `0.0.x` and prereleases stay exact. Workspace labels are version-independent; source-less generated dependency origins remain ungrouped. Target renames and incompatible versions start new histories. Producer derivation changes require a namespace version bump. The server omits ambiguous within-run keys from historical comparisons and qualifies first observations using retained reports.
- `write_path(path, content)` materializes generated text or byte-list
  files through normal actions.
- `copy_path(source, destination, inputs = [])` copies one workspace
  path by value. A directory symlink is materialized at the destination.
  Source paths are always action inputs; `inputs` adds any other paths read
  while deciding what to copy.
- `copy_path(source, destination, kind = "executable_file")` copies one file
  and marks the copy executable, for tools whose source file was generated
  without an executable mode.
- `copy_path(source, destination, kind = "tree", inputs = [])` copies
  one or more directory contents while preserving their symlink layout. Each
  source tree is automatically hashed as an input.
- `copy_path(sources, destination, kind = "files", strip_prefix = root)`
  copies a list of files into the `destination` directory as one action. Each
  file lands at its path below `strip_prefix`, and a source outside it fails
  analysis. The outputs are the copied files rather than the directory, so
  several copies can fill one destination. Prefer it over one `copy_path` per
  file: every action pays its own cache lookup and upload.
- `materialize_host_file(source, destination)` snapshots one absolute host
  toolchain file into a workspace output, preserving its permissions. Analysis
  records its [256-bit Secure Hash Algorithm digest](https://csrc.nist.gov/pubs/fips/180-4/upd1/final)
  and file mode. Execution verifies both before publishing the output through
  bounded streaming buffers. Cache restoration preserves executable permissions.
- `materialize_host_tree(source, destination)` snapshots one absolute host
  directory into a workspace directory output. Analysis and execution verify
  its content, file modes, and symbolic links before the output enters the
  cache. A symbolic link that resolves to a file outside the directory is
  snapshotted as that file, so its contents are part of the verified digest.
  A link to a directory outside it fails analysis.
- `link_path(source, destination)` declares an uncached, relative workspace
  link. The source must exist and is automatically declared as an input.
  Linked contents are not copied into the action cache, while downstream
  actions still hash them when they declare the link as an input. Windows
  hosts require permission to create symbolic links.
- `prepare_path(path, kind = "remove")` and
  `prepare_path(path, kind = "directory")` declare uncached cleanup and
  setup actions for workspace paths.
- `write_tree_digest(root, output, include_suffixes = [])` writes a
  deterministic digest listing for a workspace tree. The root is
  automatically declared as an input.
- `merge_test_coverage(target, inventory, results, output, partial = False)`
  declares an uncached observation-assembly action. `inventory` is a current
  `struo.test_inventory.v1` file; `results` contains normalized single-unit
  observation files. Every unit must appear exactly once, using its opaque
  case ID. Complete evidence requires passing units, matching collector
  identity, and identical instrumented file and line universes. The action
  preserves zero-hit files separately from positive per-unit evidence. A
  selected run must set `partial = True` and cannot establish a replacement
  checkpoint. Skipped units make evidence incomplete without failing an
  otherwise successful execution. Failed executions remain failed. The total
  input JSON size is bounded to 16 MiB, and filesystem paths must stay inside
  the workspace. Native collection and report conversion belong to target
  kinds, not this action.
- `write_archive(entries, output, sha256_output = None, format = "tar", uncompressed_sha256_output = None)`
  writes a deterministic
  [tar archive](https://www.gnu.org/software/tar/manual/html_node/Standard.html),
  uncompressed by default. Each entry declares a `file`, `directory`,
  recursive `tree`, or `symlink` (with a `target`), its archive path, fixed
  mode, numeric owner and group identifiers, and modification time. When
  requested, `sha256_output` records the
  [Secure Hash Algorithm 256-bit](https://csrc.nist.gov/pubs/fips/180-4/upd1/final)
  digest. With `format = "tar.gz"` the archive is compressed with a gzip header
  that carries no timestamp, name, or operating system, so identical entries
  produce identical bytes on every machine; `sha256_output` then digests the
  compressed bytes and `uncompressed_sha256_output` digests the tar inside.
  With `format = "zip"`, entries use fixed ZIP timestamps, declared UNIX
  permissions and symlink targets. ZIP64 supports individual files larger
  than 4 GiB. ZIP does not preserve numeric ownership or entry modification
  times. `sha256_output` digests the ZIP bytes; `uncompressed_sha256_output`
  is supported only for `tar.gz`. Archive and digest outputs must not overlap
  any source file, source tree, or each other, including through aliases.
  Output files must not be symbolic links.
- `git_acquire(*, url, revision, destination, submodules, cache_only = False)` declares
  immutable source acquisition by a full 40- or 64-character hexadecimal commit
  ID. All arguments are named, and `submodules` must explicitly be `"reject"`.
  Only anonymous HTTPS and absolute local
  `file://` URLs are supported; credentials, query strings and fragments are
  rejected. Local URLs must use canonical serialized URL spelling. Tags,
  branches and recursive submodules are not resolved by this primitive.
  The output is a source tree without repository metadata, preserving ordinary
  executable bits and contained symbolic links. Gitlinks, escaping links,
  unsupported filesystem entries and ambiguous local repository layouts fail.
  Local gitfiles, indirect object stores and existing implicit `.git` suffix
  candidates are unsupported. Destinations cannot overlap source storage or
  traverse symbolic links. Atomic publication preserves an existing destination
  on failure; cached restoration applies the same confinement checks. A retained
  tree can replay after a disjoint local origin has been removed. Host Git
  configuration and credential helpers are not consulted. Runtime transfer,
  metadata, entry-count and staging budgets bound acquisition and export.
  `cache_only = True` permits only cached source restoration. A missing result
  or evicted tree fails before reading the origin; it does not change action
  identity. Restore the cached bytes or explicitly allow acquisition to retry.
- `fetch_response(*, url, destination, trust_identity, refresh_identity, max_bytes, request_headers = {}, response_headers = [], allow_not_found = False, cache_only = False, integrity = None, authorization_env = None)`
  observes one HTTP(S) or absolute local file URL as a declared output tree.
  `git+https://` and `git+file://` observe a Git repository's raw reference
  advertisement, including symbolic references and peeled annotated tags.
  Struo runs a bounded, noninteractive `git ls-remote --symref` with isolated
  configuration, disabled helpers, no redirects and no recursive acquisition.
  Git reference observations reject `allow_not_found`, `integrity` and
  `authorization_env`; private transports are not supported. The prelude owns
  reference interpretation and version selection. A changed branch or tag does
  not change an established observation until `refresh_identity` changes.
  The URL, nonsecret trust-policy identity, explicit refresh identity and byte
  bound participate in cache identity. There is no implicit freshness interval.
  The caller owns trust-policy interpretation and changes the refresh identity
  to request a new observation. Optional `integrity` pins the response bytes
  using the same representation as `download`.
  HTTP(S) requests may declare nonsecret `request_headers`, a dictionary of
  lowercase header names and text values. `response_headers` selects lowercase
  response header names to retain; `response.json` then includes `headers`, a
  dictionary mapping present names to lists of their repeated values in wire
  order. Missing names are omitted. Both selections participate in action and
  retained-observation identity. Declarations and retained metadata are bounded
  to 64 KiB and 128 names or values; names are at most 256 bytes. Common credential
  headers cannot be declared or retained, and request routing or transport
  headers cannot be overridden. Callers must never put secrets in custom headers.
  File and Git sources reject HTTP header options. Protocol interpretation,
  pagination and trust verification remain the caller's responsibility.
  The tree contains raw `body` bytes and `response.json` with `version = 1`
  and `status = "found"`. With `allow_not_found = True`, an HTTP 404 produces
  `status = "not_found"` and an empty body. Other HTTP errors, redirects,
  transport failures and integrity mismatches fail rather than becoming absence.
  Credentials in URLs and fragments are rejected. `authorization_env` names an
  execution-time authorization header environment variable, never a cache-key
  credential. Callers must partition private observations by trust identity.
  Cached observations restore without contacting the origin. `cache_only = True`
  permits cache restoration but rejects a miss without requesting the source;
  it does not disable configured remote cache access. Missing output trees are
  repaired from retained cache data. An existing observation record remains
  authoritative when its body is unavailable: recover the original blobs or
  change `refresh_identity` explicitly rather than silently refreshing it.
  Concurrent acquisitions establish one authoritative result and restore the
  winning observation before consumers proceed. This requires a cache provider
  with atomic conditional result creation; unsupported providers fail closed.
  The guarantee lasts while the observation record is retained. Streaming, staging and runtime
  byte and deadline budgets bound acquisition. Publication is atomic, and output
  paths cannot traverse symbolic links or overlap local source storage.
- `download(*, urls, destination, integrity, extract = None, strip_components = 0, authorization_env = None)`
  fetches content pinned by `integrity` into a declared output. `urls` is an
  ordered list of `http://`, `https://`, or absolute `file://` mirrors; a
  missing, unreachable, or mismatching mirror moves on to the next one, and the
  error names every mirror when none serves the pinned bytes. `integrity` is a
  [Subresource Integrity](https://www.w3.org/TR/SRI/) string such as
  `"sha512-<base64>"`, checked against its strongest hash when it lists
  several, or a one-entry dict such as `{"sha256": "<hex>"}`. Distinct
  alternatives for the strongest algorithm are rejected rather than silently
  selecting one. `sha1`,
  `sha256`, `sha384`, and `sha512` are supported. With `extract = None` the
  file is kept byte for byte; `"zip"`, `"tar"`, and `"tar.gz"` expand it into
  a directory, dropping the first `strip_components` path components of every
  entry and skipping entries left empty. Tar extraction skips hard links,
  keeps symbolic links only inside the destination, and normalizes file modes
  to 0755 or 0644 by their execute bit. The cache key covers the integrity,
  extraction, and destination, never the URLs or the credential, so a pinned
  fetch hits the cache across machines whatever mirrors each one lists.
  `authorization_env` names an environment variable holding the whole
  Authorization header value, read only while the action executes.
  File mirrors must be regular files. Tar headers, extension data, and padding
  share a bounded metadata allowance separate from expanded contents. Archives
  that exceed either allowance fail rather than publishing a partial tree.
  Tar paths, link targets, and GNU long-name extensions are limited to 4096
  bytes before text conversion. HTTP redirects do not send a Referer header,
  so signed URL query parameters do not leak through it.
- `extract_archive(*, source, destination, format, strip_components = 0)`
  extracts a regular workspace file into a cacheable directory output.
  `format` is `"zip"`, `"tar"`, or `"tar.gz"`; `strip_components` removes
  leading entry path components. The source is automatically included in the
  action's inputs, so changed archive bytes invalidate extraction. Sources may
  be generated by earlier actions. For nested archives, first extract the outer
  archive, then pass its inner archive to a second `extract_archive` action.
  Source symlinks, symlink destinations, and destinations overlapping the source
  are rejected, including aliases. Archive and expansion limits match `download`,
  using the source file size to determine the expansion allowance. Archive bytes
  and the expansion allowance reserve staging together; cancellation retains
  admission until filesystem work stops. Invalid archives leave an existing
  destination unchanged. Successful extraction replaces the destination tree.
- `extract_zip(source, destination)` extracts a workspace ZIP file into a declared
  directory output. The archive is a hashed input. Neither path may pass
  through a symbolic link within the workspace. Extraction uses the same
  entry, expansion, and path-safety checks as `download_and_extract`.
- Providers that expose files needed during dependent analysis can return
  `materialize_before_dependent_analysis = True` in their provider dictionary.
  The scheduler restores that target's cached outputs before analyzing consumers.
  These providers cannot also publish early ready outputs.
- `download_and_extract(url, sha256, destination, authorization_env = None)`
  is `download` with one URL, a sha256 pin, and `extract = "zip"`. It
  streams a checksum-pinned [ZIP archive](https://www.loc.gov/preservation/digital/formats/fdd/fdd000354.shtml)
  into a declared directory output. An optional environment-variable name
  provides a web Authorization header only while the action executes, so its
  value is excluded from action declarations, cache keys, logs, and evidence.
  Runtime policy defaults to a 4 GiB downloaded archive and one million entries.
  Expanded regular-file data is capped at 4 GiB, or 64 times the declared download
  length when that is smaller. Symlinks and directories have separate metadata
  and entry-count limits; this is not a hard filesystem-space ceiling. Highly compressible archives exceeding this bound are
  refused. Archive bytes and the expansion bound are reserved together, so small
  known-length downloads can run concurrently without an extraction admission
  cycle. Unknown-length downloads reserve the full worst case and can serialize.
  Downloads share admitted staging, have a
  30-second progress-stall bound, and must finish within 30 minutes, including
  staging waits and private archive writes. Checksum validation and extraction
  follow download completion; extraction retains admission until its physical
  filesystem work ends rather than being treated as cancellable.
  ZIP metadata is checked before decoder allocation. Multi-disk archives,
  prefixed data, trailing bytes, inconsistent ZIP64 records and excessive
  metadata are refused. Embedded end records with excessive entry counts may
  also be refused to prevent decoder fallback from bypassing the limits.
- `toml_decode(src)`, `yaml_decode(src)` and `json_decode(src)` decode data
  into Starlark values. `json_decode(src, trailing_commas = True)` accepts
  trailing commas after values, not missing values. With `capture_errors = True`,
  JSON decoding returns `{"value": decoded, "error": None}` on success and
  `{"value": None, "error": message}` on a parse error. A successful JSON null
  has both fields set to None. Without this option parse errors fail evaluation.
  With `report_duplicates = True`, the result is an envelope with `value` and
  `duplicates`, plus `error` when error capture is enabled. Each duplicate has
  `path`, an array of containing object keys and array indices, and `key`, the
  repeated decoded member name, plus `previous` and `value` for both member
  values. The decoded result retains normal last-member-wins semantics; the
  caller decides which objects prohibit duplicates and validates overwritten
  value types. Reporting accepts at most 16 MiB of source, 32768 duplicate
  records and 16 MiB of serialized metadata, charged before copying values.
  Captured parse failures return an empty duplicate list rather than partial metadata.
  Resource-limit failures always fail evaluation, even with `capture_errors = True`,
  so a resolver cannot mistake exhausted analysis resources for an invalid candidate.
  YAML scalar mapping keys become strings; keys that collide after conversion fail.
- `xml_decode(text, preserve_comments = False)` decodes UTF-8 XML 1.0 into a record with qualified
  `name`, an `attributes` dictionary, immediate `text`, and ordered `children`.
  Child text is not included in its parent's text, and mixed-content positions
  are not retained. With `preserve_comments = True`, each element also has an
  ordered `comments` list of its immediate comments, sharing the decoded-content
  budget. Comments outside the root are not retained. Numeric and predefined
  XML entities and CDATA are supported.
  Literal line endings normalize to LF; literal attribute whitespace becomes
  spaces, while numeric references preserve the referenced character.
  DTDs, external or unknown entities, invalid namespace bindings, XML 1.1 and
  non-UTF-8 declarations fail. Namespace declarations containing entity
  references or literal tabs or line endings are not supported.
  Limits are 4 MiB of source, 64 element levels, 32,768 elements, 128 active
  namespace bindings, and 2 MiB of decoded text and attribute values combined.
  Expanded attribute names have a cumulative 16 MiB processing budget, charging
  namespace URI and local-name bytes before duplicate-name checking.
- `url_normalize(text)` parses an absolute URL and returns its standard
  serialization using WHATWG URL semantics. HTTP(S) host case, default ports
  and dot segments normalize; query ordering, fragments and escaped separators
  remain URL components, not decoded dependency identities. Non-special schemes
  follow their own URL rules, so their host case and explicit ports may remain.
  Relative URLs and invalid hosts or ports fail. With `capture_errors = True`,
  it returns `{"value": normalized_url, "error": None}` on success or
  `{"value": None, "error": message}` on a parse error instead of failing.
  This pure codec does not fetch
  URLs or apply ecosystem-specific source naming rules.
- `percent_decode(text)` decodes percent-encoded UTF-8 once. Literal `+`
  characters and malformed percent escapes stay unchanged; invalid decoded
  UTF-8 fails instead of inserting replacement characters.
- `form_urlencode(pairs)` encodes ordered string pairs as an
  `application/x-www-form-urlencoded` body, preserving duplicate names.
  Spaces become `+`; literal plus signs become `%2B`.
  `form_urldecode(text)` returns ordered two-string lists, preserving duplicate
  names and empty values. It decodes `+` as a space, preserves malformed
  percent escapes, skips empty separators, and rejects invalid decoded UTF-8.
  Set `lossy = True` explicitly to replace invalid decoded UTF-8 with U+FFFD.
- `unicode_normalize(text, form = "NFC")` normalizes Unicode using `NFC`,
  `NFD`, `NFKC`, or `NFKD`. Other forms fail.
- `unicode_is_xid(text, position = "start")` checks Unicode 17 XID_Start
  or, with `position = "continue"`, XID_Continue. Supply exactly one Unicode
  scalar. Empty strings, multiple scalars and other positions fail. Language
  exceptions, such as allowing an underscore initially, belong in the caller.
- `content_digest(text, algorithm, input_encoding = "utf8")` hashes the decoded
  input bytes and returns
  lowercase hexadecimal. Supported algorithms are `sha1`, `sha256`, `sha384`,
  `sha512`, and `blake3`. Input encoding is `utf8`, `utf16le` (without a byte
  order mark), or `hex` (strict hexadecimal byte pairs). Invalid encodings
  fail. This pure function performs no file reads or Unicode
  normalization. Use `unicode_normalize` first when a format requires it.
- `plist_decode(src)` decodes an XML property list into Starlark values. Dates
  become RFC 3339 strings and data becomes base64 strings.
  Documents nested more than 256 levels deep fail.
  `plist_encode(value)` encodes dictionaries with string keys, lists, tuples,
  strings, integers, floats, and booleans as an XML property list, keeping
  dictionary insertion order. Any other value fails, so data and date values
  read by `plist_decode` are written back as strings.

Portable file actions derive their cache keys from their operation and consumed
inputs, not from unrelated actions declared earlier by the same target. Copy,
link, tree-digest, and archive actions infer their direct source inputs. Use the
`inputs` argument for additional paths that influence the operation. Portable
actions still execute in declaration order, and Struo hashes generated inputs
directly. Blocking file operations and output capture own their scheduling
reservations until the work stops, even when the caller is cancelled. A cancelled
observer does not publish a completed action-cache entry for partial work.

Use these primitives to express resolver commands, source filtering, file
formats, tool selection, compiler flags, provider conventions, and action
layout.

### Isolated supplied-source evaluation

`starlark_loads(source)` parses supplied source and returns its literal load
identifiers in source order, preserving duplicate occurrences. Escapes in string
literals are decoded by the parser. Comments and strings resembling load
statements are ignored. This function does not evaluate code, load modules, or
access files. Invalid syntax fails. Limits are 1 MiB of source and 16,384 load
occurrences; parsing reserves 64 MiB from the analysis memory budget.

`evaluate_starlark(source, bindings = {...}, exports = [...], modules = {...}, load_aliases = {...},
preamble = "", module_preamble = "", capture_errors = False, recording = False)`
evaluates supplied Starlark text without ambient file, process, network or action
capabilities. Bindings and exported values must be JSON-compatible. Every load
must be supplied explicitly in `modules`, keyed by its load identifier. Root
bindings and `preamble` remain root-local; `module_preamble` supplies source-defined
APIs to loaded modules. Outer functions cannot be injected into this evaluator.
Optional `load_aliases` maps each source ID to a dictionary from literal load
identifiers to supplied module IDs. The root source ID is `<source>`; other
source IDs are keys in `modules`. Lookup is exact, with no path interpretation.
Aliases preserve canonical module identity and freezing. Unknown source or
destination IDs fail. There are at most 65 source maps and 16,384 aliases,
charged to the shared input-conversion budget.

By default, the result maps requested export names to their values. With
`recording = True`, source code can call `record_intent(value)` and
`recorded_intents()`; the result becomes `{exports: {...}, records: [...]}`.
The recording sink belongs to one invocation, including calls from frozen loaded
functions. With `capture_errors = True`, the result also contains `error`, either
`None` or a bounded runtime-error string, and retains only exports and records
created before that error. Parse, load, scope, stack, resource, invalid-recording
and output-conversion failures remain fatal.

Three capabilities are available only inside the isolated evaluator:

- `opaque_record(fields)` copies a string-keyed field map into a record with
  readonly named attributes and identity equality. Equal-looking records remain
  distinct. Nested values follow ordinary Starlark mutability and module-freezing
  semantics. There are at most 256 fields.
- `opaque_lookup(values)` copies a string-keyed map into a readonly lookup with
  indexing, membership and `get(key, default = None)`. It is always truthy and
  has identity equality, but supports neither iteration nor length queries.
  Nested values follow ordinary module freezing. There are at most 256 entries,
  with keys bounded to 1,024 UTF-8 bytes.
- `invocation_proxy(fields, handler, on_export = None)` adds dynamic member calls to readonly
  explicit fields. `proxy.name(*args, **kwargs)` calls the source-defined inner
  `handler("name", args, kwargs)` when `name` is not an explicit field. Loaded
  frozen handlers are supported; native handlers and outer callable injection
  are rejected. There are at most 256 explicit fields and 256 combined call
  arguments; field, member and keyword names are bounded to 1,024 UTF-8 bytes.
  Optional source-defined `on_export(binding_name)` receives Starlark module-level
  assignment notifications before each binding is stored. Its return value is
  ignored. Aliases and repeated assignments notify separately; local variables,
  container contents and imports do not. Explicit module-level rebinding of an
  imported proxy does notify. Frozen callbacks remain usable in the current
  isolated evaluation. The caller owns source identity and canonical-name policy;
  this notification does not infer either. Export names have the same 1,024-byte
  bound, and notifications consume the shared invocation budget.

Records, lookups, proxies and bound members cannot be exported or recorded as JSON.
Extract their JSON-compatible fields or results explicitly. Allocation and calls
consume the shared invocation budget. Evaluation is bounded to 1 MiB of source,
64 modules with load depth 32, 256 requested exports, 1 MiB of converted JSON,
65,536 JSON nodes, JSON depth 64, one million evaluation ticks and 16 MiB of
accounted evaluator allocation. It reserves 64 MiB from analysis admission and
fails rather than waiting while enclosing analysis holds resources. These are
in-process execution limits, not an operating-system sandbox for hostile code.

## Actions

Native adapters can use the Apple kinds' `prebuild_actions`,
`prepackage_actions`, and `postbuild_actions` attributes for ordered serialized
script declarations. Preparation actions precede compilation or resource
processing. Pre-package actions run after linking but before resource processing.
Shell script records execute in the workspace so absolute native settings and
in-place product edits agree with the declared output locations. Their caching
still depends on complete input and output declarations; it does not imply
filesystem isolation.
They can generate resource files and declared resource-bundle trees. Post-build
actions follow product assembly and precede final signing. Records carry a
shell or argument list, environment, workspace-relative inputs and outputs,
working directory, and an explicit cacheability decision. Native Xcode
records also retain their phase identifier and original build directory so
the target kind can map environment values and paths to the configured
execution directory. Scripts without complete declarations must bypass the
cache. After an untracked product script, the bundle tree is captured again
so later actions consume modified and newly created files and respect deletions.
A replaced output tree supersedes earlier records for its children. Stale
top-level signatures are removed before these scripts; final
signing and subsequent scripts consume the updated tree.
Native records may carry `unresolved_file_lists` to retain bootstrap-dependent
phases during import; executing such a record fails until those settings resolve.
Tool records can select `momc`, `intentbuilderc`, or `xcstringstool` through
`tool`, with an `args` list, declared `inputs` and `outputs`, and `cacheable`.
The Apple target kind resolves the tool from the selected Xcode installation
and includes its identity in the action's cache key.

`run_action` accepts:

- `argv`: command and arguments as strings or `cmd_args` fragments.
- `inputs`: workspace-relative files and directories hashed into the
  action digest, as a transitive set or a list of strings and transitive sets.
- `outputs`: workspace-relative outputs the action must produce. Struo creates
  their parent directories. If a previous action version left a file where a
  managed output now requires a directory, Struo replaces the stale file.
  Later directory outputs supersede older child records. Later child outputs
  override earlier directory snapshots during restoration.
- `clean_paths`: workspace-relative paths to remove before a fresh
  command execution. Cache hits restore outputs without running the
  command. In an input sandbox, cleanup affects only staged copies, never
  the source workspace. Setup cannot traverse staged symlink ancestors.
- `create_dirs`: workspace-relative directories to create before a fresh
  command execution. Existing sibling contents are not read, captured or
  added to the command's inputs or outputs. With local input sandboxes or
  Docker provider execution, directory setup applies inside the worker after
  input staging. Explicit argument files are restored after cleanup. It does not
  copy coordinator scratch contents as implicit inputs or mutate
  coordinator-only setup paths. Other
  remote adapters currently reject nonempty command directory setup.
- `cwd`: workspace-relative directory to run the command in. Defaults to
  the workspace root when omitted or `None`.
- `env`: string environment variables.
- `resources`: optional keyword-only dictionary of per-action resource estimates.
  Omitted, `None`, and `{}` keep the defaults: one CPU slot, the pool's
  undeclared memory estimate (normally 250 MiB), and no named slots. The only
  accepted keys are `cpu_slots` (positive integer), `memory_bytes` (nonnegative
  integer bytes, with `0` selecting the undeclared estimate), and `slots`
  (dictionary of string names to nonnegative integer counts). A zero named-slot
  count removes that requirement. CPU and named-slot counts must fit the host's
  unsigned pointer width; memory bytes must fit an unsigned 64-bit integer.
  Booleans, floats, strings, negative values, unknown keys, and invalid dictionary
  shapes fail analysis. For example,
  `resources = {"cpu_slots": 1, "memory_bytes": 2 * 1024 * 1024 * 1024, "slots": {"device": 1}}`.
  A named slot stands for a host resource such as a device or simulator: two
  actions that name the same slot never run at the same time, even in separate
  Struo processes run by the same user, such as the parallel batches of
  `struo test`.
  These are admission estimates, not guaranteed minimums: Struo clamps requests
  to the available host pool budget. Built-in compiler target kinds declare
  their own estimates, including 4 GiB for Swift compilation, 2 GiB for Rust
  compilation and build scripts, 1 GiB for C-family compilation, 512 MiB
  for native archiving, and 8 CPU slots with 4 GiB for a Mix project compile.
  Larger projects may need target-kind-specific estimates. On Tuist remote
  execution, an action that declares more than two CPU slots or 4 GiB runs in
  the smallest worker VM that holds both, up to the largest the account's
  limits allow; other actions run in the default VM.
- `sandbox`: local filesystem sandbox policy. `off` uses the current
  workspace view. `inputs` runs in an action-private workspace view
  populated from declared inputs and copies declared outputs back after
  a successful command. `copied-inputs` provides the same isolation but
  materializes private input copies for tools that cannot consume symbolic
  links. Both isolated modes create parent directories for declared outputs
  inside the private workspace. Use `struo query validate-actions` to run an
  uncached contract investigation that checks created, modified, and deleted
  paths and returns structured repairs. On Linux (x86-64 and arm64) and macOS
  it also traces reads and reports each undeclared workspace file the action
  read.
  `read-only-workspace` instead preserves original absolute paths while denying
  writes outside fresh private scratch. It requires `cacheable = False`,
  `network = "deny"` or `network = "bind-only"`, explicit environment, and local execution.
  `bind-only` permits IP socket creation and binding but not listening, connections
  or traffic. It is rejected with other sandbox modes and remote execution.
  Only distinct declared `stdout` and `stderr` outputs under `.struo/out/` are
  supported: the child receives pipes, and Struo publishes their literal bytes
  after execution, rejecting symbolic-link ancestors. Input staging, filesystem
  setup, argument files, intermediate outputs and access auditing cannot be
  combined with this policy. `TMPDIR`, `TMP` and `TEMP` name private scratch;
  an omitted `HOME` defaults there. No ambient environment is inherited.
  Linux requires bubblewrap, Landlock and supported seccomp enforcement;
  unsupported hosts fail closed. The macOS implementation uses Seatbelt.
  This policy also denies external IPC that could delegate writes, so tools
  requiring an external service or unsupported system operations fail rather
  than falling back to an unconfined command.
- `timeout_ms`: optional positive integer execution deadline in milliseconds.
  Applies to both cacheable and uncacheable commands, including output draining.
  Omit it for no action deadline. It does not bound time waiting for scheduler
  admission. Cleanup terminates the supervised process group; detached processes
  and uninterruptible operating-system waits are not a strict wall-clock guarantee.
- `success_exit_codes`: integer list whose members mean the command completed
  and its declared outputs are valid. Defaults to `[0]`. Use this for tools
  that report valid findings with a nonzero process code. Accepted codes are
  normalized to success. If the list excludes `0`, a process exiting with `0`
  fails instead of being cached as successful. After upgrading, actions whose
  list excludes `0` run once more instead of reusing earlier results. Policies
  including `0` keep their action-cache keys.
- `cacheable`: `True` by default. Set `False` for interactive or local
  side-effect actions. Uncacheable commands that run directly in the workspace
  (`sandbox = "off"`, without network denial) record directory and symlink outputs
  as fingerprints, not restorable contents. So do uncacheable local commands
  with an input sandbox or network denial when the action sets `intermediate`.
  Keep these outputs unchanged until their consumers finish. If an output needs
  restoration after cleanup or replacement, Struo refuses rather than installing
  its fingerprint as file contents. Make the producer cacheable, or use an input
  sandbox without `intermediate`, when consumers need restorable outputs.
  Consumers of these fingerprint-only outputs execute afresh, even when their
  own `cacheable` setting is `True`, because older cached results may contain
  fingerprint text instead of the original contents. This also applies to
  implicit same-target inputs through `depends_on_prior_actions`. Fresh results
  still use normal cache publication; ordinary file and restorable artifact
  inputs retain cache reuse. A raw file with bytes exactly equal to an earlier
  fingerprint at the same path cannot be restored during that invocation.
- `inherit_parent_env`: `False` by default. Set `True` only on an
  unsandboxed local run action that should behave like a command
  launched from the user's development shell. Explicit `env` values take
  precedence. Cacheable actions capture the effective UTF-8 environment when
  preparing execution and include it in cache identity. Environment values are
  not stored in the derived graph. Targets containing these actions revisit
  action preparation on each invocation rather than reusing a whole-target
  outcome, so caller environment changes cannot bypass cache-key validation.
- `depends_on_prior_actions`: `True` by default. When true, each action key
  includes prior actions declared by the same target and acts as an ordering
  barrier. With `False`, declared input and output paths determine ordering;
  every consumed generated file must be listed in `inputs`. On a cache miss,
  unrelated cached outputs remain deferred until an ordered action or a requested
  output needs them. Declared filesystem changes that overlap cached outputs,
  including uncertain path aliases, retain conservative restoration before
  execution. This does not change action keys.
  Built-in Rust crate compilation uses this content-based mode: its declared
  inputs include its own build-script output directory and stdout directives,
  plus dependency-generated directories and directives. Rust providers carry
  generated output directories in `transitive_build_script_inputs`, not the
  source files that produced them, so downstream linking and build scripts
  consuming dependency metadata hash and materialize those generated files.
- `ready_outputs`: optional list of early-output declarations, each with
  `path`, `stream` (`"stdout"` or `"stderr"`), and `event` (a nonempty string map).
  The path must also be in `outputs`. A newline-delimited JSON object on the
  selected stream announces readiness when all event fields match exactly.
  Lines over 64 KiB and malformed JSON are ignored. Streams cannot be redirected
  when observed this way. Missing notifications fall back to normal completion.
  Optional `rendered_field` selects a string field to display from JSON objects
  on that stream instead of raw JSON; objects without that field are control
  events and are hidden. Non-JSON output remains visible. Captured streams stay
  unmodified in the cache, and failure messages apply the same projection.
  The announced path must be an immutable regular file, not an intermediate
  output, and must not overlap another action's writes or cleanup. Producers with
  `ready_outputs` cannot contain deferred action expansion, and expansions cannot
  declare early outputs. Do not change its bytes after notification. Struo captures
  and hashes the file before releasing consumers, then checks its digest again
  at producer completion.
  Early readiness is not action success: the producer retains its resource
  reservation and output ownership until it finishes, and a producer failure
  still fails the build. Cacheable local commands with `sandbox = "off"` can
  publish early; sandboxed commands, remote execution and cache hits use the
  completion barrier.
  Readiness does not replace declared inputs or change content-based cache keys.
  Targets analyzed against incomplete dependencies do not reuse or record a
  whole-target outcome; their individual actions retain normal cache lookup.

  Built-in Rust libraries on Unix emit metadata and link output from one rustc
  invocation. Library consumers use metadata when available, while linking,
  procedural macros and build scripts still require full artifacts. Rust providers
  expose the optional metadata path as `rmeta` and its dependency closure as
  `transitive_metadata`; consumers fall back to `rlib` and `transitive_rlibs`
  when metadata is unavailable. Registry source materialization and Windows
  retain the full-artifact producer barrier.
  Explicit diagnostic-format or color flags also retain that barrier rather than
  overriding the requested diagnostics.
  Incremental compiler state remains disabled; no mutable local state is hidden
  from action cache identity.
- `intermediate`: `False` by default. Set `True` on an action whose outputs only
  later actions of the same target read, such as a step that feeds the next
  one. When the action is a cache hit, its outputs stay in the cache instead of
  being written to disk at the end of the target, and are restored only when a
  later action that reads them has to run. When an uncacheable action with an
  input sandbox sets it, Struo records directory and symlink outputs as
  fingerprints instead of storing their contents in the cache, as described
  under `cacheable`.
- `input_discovery`: optional keyword-only dict for a command that reports
  which files it read, as compilers do with a depfile. Its keys:
  - `depfile`: a workspace path the command writes in Make dependency syntax.
    Struo removes it before the command runs and does not cache it.
  - `record`: a workspace path, not one of `outputs`, where Struo writes what
    the command read. It is cached as an extra output of the action.
  - `candidates`: inputs the command may or may not read, such as a package's
    whole directory.

  When the action runs locally without a sandbox, the candidates leave its
  cache key. After a run, Struo records the digest of every workspace file the
  depfile names, inside the candidates or not, or of every candidate when the
  command wrote no depfile. A cached result is reused only while each recorded
  file still has its recorded digest. Struo keeps the results of the last
  eight runs that read different contents, so reverting an edit reuses the
  result from before it. Files outside the workspace and under `.struo/` are not recorded. Under a sandbox
  or remote execution, the option is ignored and every input stays in the key.
  `struo query affected-tests` reads declared inputs only, so declare a file
  that tests should be selected for even when the command reports it.
- `toolchain_identity`: optional string folded into the action digest.
- `identifier`: stable diagnostic label.
- `display_name`: optional human-readable name, such as `Compile main.c` or
  `Link application`. This keyword-only presentation field does not replace
  `identifier` or change the action's cache key. Do not include secrets,
  command arguments, or absolute host paths in names. Control characters are
  normalized to spaces to keep names on one line.
- `source_files`: optional keyword-only list of repository-relative file paths
  associated with the action. One file uses a one-element list; an action
  operating on several files can list each one. Omitted or `None` means no
  source links. Paths use forward slashes and cannot contain absolute paths,
  drive prefixes, backslashes, empty segments, `.` or `..` segments, or control
  characters. These are links, not additional inputs or outputs.

All executable action primitives, including portable file actions, accept
`display_name`, `source_files`, and `presentation` as optional keyword arguments. Portable file
operations supply readable default names when no name is given. Bundled target
kinds give compilation, linking, testing, packaging, and setup work descriptive
names. Use `source_files = _action_source_files(paths)` to supply a descriptor
of workspace source paths. Struo resolves this presentation-only descriptor
while collecting action metadata, memoizing file selection and repository
mapping without adding execution observations or invalidating cached builds.
It excludes directories, generated `.struo` paths, absolute host files, and
nonportable repository paths. Entries must be strings. It maps files relative
to the nearest Git checkout, including worktrees, and honors an explicit
`GIT_WORK_TREE`. Without a checkout, paths remain workspace-relative.

```python
run_action(
    argv = [compiler, "-c", "src/main.c", "-o", object_file],
    inputs = ["src/main.c", "include/api.h"],
    outputs = [object_file],
    identifier = "compile-main",
    display_name = "Compile main.c",
    source_files = ["src/main.c"],
)
```

The optional `presentation` record describes ecosystem-native context without
changing execution or cache identity:

```python
presentation = _action_metadata(
    package = _action_package("custom", "library", version = "1.2", origin = "registry"),
    platforms = [_action_platform("custom", "native-target", label = "Target platform")],
    context = [_action_context("custom.mode", "release", label = "Release")],
)
```

A package may contain `ecosystem`, `name`, `version`, `revision`, `digest`, and
`origin`. A platform has a stable `scheme` and `id`, an optional display `label`,
and optional `usage` (`product` or `build-tool`). A context entry has a stable
namespaced `key` and `value`, and an optional display `label`. All fields default
to empty; omit irrelevant concepts. Declared output platforms are not execution
worker placement. Versions, VCS revisions, content digests, SDK levels, and
compiler versions are separate concepts. Never copy raw environment maps,
credentials, authenticated URLs, or host paths into presentation.

Struo retains at most eight platforms and eight context entries, with at most
2048 bytes of string data in total. Names are bounded to 128 bytes, namespace
keys to 64 bytes, identifiers and values to 256 bytes, and display labels to
128 bytes. Invalid or oversized identifiers are omitted rather than truncated;
malformed optional records are ignored rather than failing execution. Labels
normalize control characters to spaces and oversized labels are omitted.
`expand_actions(..., presentation = ...)` passes platforms and context to
children that do not declare their own metadata, but never inherits package
ownership into unrelated generated actions.

Bundled producers select only owned facts: Cargo package versions and compiler
triples, Apple output triples, Go OS/architecture and effective cgo settings,
Kotlin JVM levels, Android API levels and native ABIs, Zig's effective optimize
mode, OCI platform sets and immutable digests, Mix environment and dependency
identity, and known test/task/build context. Mix registry dependencies use the
`hex` ecosystem and a package version; Git/local dependencies use `mix`, with a
Git revision or no version respectively. Opaque CMake/Bazel/React Native steps
never claim invisible internal package graphs or worker platforms. Shell/file
operations, runtime test runners, and other actions may correctly omit package
or platform information. Cargo's ambiguous workspace `0.0.0` default is omitted
unless an explicit package version is available. Cargo resolvers annotate
host-tool outputs with the schema-declared `_cargo_host_tool` boolean. This
marker controls presentation and logical-history role, not scheduling or execution placement. The optional, nonconfigurable `_cargo_resolver` string records the resolver's logical label so separate resolver declarations in one package keep distinct histories, including host tools. It does not enter execution or cache identity.

Struo includes this metadata in per-action completion events and preserves it
when replaying cached target outcomes. An event server can show the name and
link each file at the run's Git revision using its own repository integration.
Older servers ignore the additional optional fields; no protocol upgrade or
new required feature is necessary. If optional presentation fields exceed the
server's event-size limit, Struo retains the source links that fit and may omit
an oversized display name or structured context. The action's identity, timing, and result are
preserved.

Consumers must include staged output paths in their declared inputs. Mentioning
a path only in arguments or environment variables does not guarantee that a
cached staging action materializes it. Prefer disjoint staged output trees
rather than a parent directory followed by overlapping child copies. If a native
consumer requires a complete build tree followed by application overlays, each
child copy must declare the staged parent as an input so it is restored first.

Optional toolchain and action identities are encoded separately in the input
hash, including presence and embedded separators. Equal concatenated text in
different fields cannot share a cache key. This identity encoding invalidates
older declared-action cache entries once without changing artifact formats.

The declared action is its executable cache contract. Struo hashes its operation,
arguments, argument files, environment, working directory, path setup,
toolchain identity, declared input contents, and dependency action digests.
Changing target-kind module source without changing that declaration does not
invalidate the action. A rule edit that changes any declared behavior or input
still produces a new digest.

Consecutive actions with `depends_on_prior_actions = False` may run concurrently
when their declared reads, writes, argument files, and cleanup paths do not
conflict. Uncacheable actions and ordering barriers remain sequential. Both
target and action concurrency respect the command's memory budget. Independent
graph targets become ready after their dependencies complete. Command preparation,
portable filesystem operations, output capture, producer repairs, and cached output
restoration use shared invocation admission. Inputs are restored before admitting
their consumer, and each restore attempt releases its admission before repairing a
missing producer. Cancellation does not release a reservation or action lock while
its blocking filesystem work still runs. These execution guards do not change
cache identity or authorize remote graph placement.

## Transitive Sets

Providers often pass a list up the graph that grows with every dependency, such
as headers, include directories, or libraries to link. Copying each
dependency's list into a new one makes the cost of a deep graph grow with the
square of its depth. A transitive set avoids the copy: it holds the target's own
items and references to its dependencies' sets.

```python
headers = transitive_set(
    direct = own_headers,
    transitive = [dep.get("transitive_headers") for dep in ctx["deps"]],
)
```

- `transitive_set(direct = [], transitive = [])` returns a set of strings.
  Entries of `transitive` may be transitive sets, lists of strings, or `None`,
  which is skipped, so a target kind can read dependencies that still provide
  lists.
- The set's items are its direct items, then each entry of `transitive` in
  order, keeping only the first occurrence of each item. That is the list a
  target kind gets by concatenating its own items with each dependency's list
  and removing duplicates, so switching to a set preserves execution inputs
  and arguments. Cache identity also includes set structure; adopting a set
  can invalidate an existing cache entry.
- `set.to_list()` returns the items as a list. It costs the size of the whole
  set; call it only where the items are consumed. Iterating a set, `len`,
  `in`, and `+` fail with a message that points at `to_list()`, so a target
  kind never flattens a set by accident.
- `set.to_list(order = "topological")` places each node before its children,
  including shared children reached through several parents. It uses reverse
  postorder with right-to-left child traversal, preserving left-to-right
  sibling order where dependency constraints allow. Direct items within a
  node keep their order, and duplicate items appear once. The default order
  is `"preorder"`; other order names are rejected. This option only affects
  the returned list, not the set's identity or action-argument traversal.
- `run_action(inputs = ...)` accepts a set or a list of strings and sets.
  Action declarations retain shared set references rather than copying their
  transitive items. Consumers see the same flattened order: list entries keep
  their duplicates, and each set contributes its preorder, deduplicated items
  in place. Persisted declarations use compact digest references for sets and
  resolve them from the workspace before execution; missing references fail
  resolution. Plain string lists keep their existing array representation.
  Input identity composes child digests and binds each input's path, category
  and resolved contents, so changing generated contents invalidates actions
  even when their path sets stay unchanged.
- `cmd_args` retains sets and formatting in the action declaration, including
  response-file contents. Persisted fragments store compact set references;
  replay resolves them from the workspace before materializing arguments.
  Command identity includes the ordered literal arguments, set structure,
  formatting, and `before_each` values without expanding the sets. Changing
  fragment layout can change that identity even when execution arguments are
  unchanged.
- A set is true when it has at least one item, and two sets are equal when
  they hold the same items in the same structure.
- A set returned in a provider reaches dependents as the same set, not a copy.
  Struo stores it under the workspace's `.struo` directory, so a provider kept
  by one invocation still resolves in the next. Before reusing a cached
  provider, Struo validates its referenced nodes and descendants through the
  session's shared registry. Missing or damaged nodes trigger reanalysis,
  which rewrites unverified nodes even when their parent files still exist.

A provider field that may hold either a list or a set, such as one read from
dependencies of several target kinds, can be read as a list with the common
prelude helper `_transitive_list(value)`.

The built-in C target kind provides its transitive headers, include
directories, defines, libraries, archives, and data as sets.

Link options keep their order and repetition within a library, since an
option and its argument, such as `-framework Foo`, belong together. The common
prelude helpers `_linkopt_groups`, `_dep_linkopt_groups`, and
`_linkopts_of_groups` keep each library's options as one group in a
transitive set, so a library reached along several paths contributes its
options once. Flattening uses topological order so a shared dependency follows
all libraries that depend on it, preserving static-library resolution. The C
and Zig target kinds provide these groups as
`transitive_linkopt_groups` beside the flat `transitive_linkopts` list.

## Deferred Action Planning

`expand_actions(implementation, inputs, outputs, args)` declares a planning
barrier. After preceding actions finish, Struo restores its `inputs` and calls
the named exported Starlark function from the same module environment. This
lets a compiler's dependency scan describe further cacheable actions without
running the compiler during initial analysis.

Declare every file the callback reads in `inputs`, including dependency
artifacts it hashes or inspects. A cached dependency can leave those files in
the cache rather than on disk; the planning barrier restores only declared
inputs before calling the callback.

The callback receives `ctx.args`, `ctx.inputs`, `ctx.outputs`, `ctx.build_dir`,
and `ctx.label` (`id` and `package`). It declares ordinary actions and returns
`None` on success, or one structured diagnostic with `code`, `message`,
`target`, `attribute`, and `repairs`. Every promised output must be produced
by a declared action. Recursive expansion is rejected. The callback runs under
the resource budget, and its child actions use normal caching and scheduling.

```python
def finish_plan(ctx):
    scan = json_decode(host_file_read(workspace_root() + "/" + ctx["inputs"][0]))
    run_action(
        argv = [ctx["args"]["compiler"]] + scan["arguments"],
        inputs = scan["inputs"],
        outputs = ctx["outputs"],
    )
```

Initial action queries show the scan and planning barrier, not the expanded
commands. Isolated contract validation reports this limitation rather than
running prerequisite builds. Execution evidence contains the expanded actions.
Targets with deferred actions currently replay planning on warm builds instead
of using the whole-target shortcut; their individual actions still reuse cache
entries.

`content_sha256(text)` hashes text without filesystem access.
`host_tree_sha256(path)` hashes an absolute host directory's contents and
structure, using metadata-validated cached digests on later invocations.
It records the tree as an analysis observation and rejects symbolic links
that escape the tree. Entry paths and symlink targets must be valid UTF-8;
invalid text is rejected rather than assigned an ambiguous digest. Literal
backslashes in Unix names remain literal characters, while Windows directory
separators use the portable forward-slash spelling.
Together with `host_file_sha256(path)`, these primitives
let target kinds include host tools and development kits in action identity.
They identify host inputs; they do not make those inputs remotely available.

## Apple Worker Toolchains

Apple target kinds consume `execution_context().properties.apple` when remote
execution is selected. The versioned description binds compiler and SDK paths
to the selected immutable environment. It must declare `schema_version = 1`,
matching `environment`, `os = "linux"`, `arch` (`arm64` or `x86_64`), absolute
worker `bin`, `developer_dir`, `tools`, and an `sdks` dictionary keyed by SDK
name, such as `iphonesimulator`. Each SDK declares `sdk_path` and `resource_dir`;
optional `plugins` and `plugin_server` must be supplied together. Optional
`programs` paths select tools such as `rcodesign`, `libtool`, or `lipo`.
Optional `env` contains explicit worker environment variables. Optional SDK
`profile_runtimes` maps platform suffixes to installed profiling archives.

The image and complete description contribute to toolchain and analysis
identity. Worker paths are not inspected or executed on the coordinator, and
coordinator environment variables are not inherited. The native Xcode resolver
still reads the original project and resolves package sources on macOS;
declared inputs and dependency outputs transfer through normal action staging.
Missing or mismatched descriptions fail rather than selecting coordinator
compilers. Local analysis retains existing host tool discovery.

This cross-host path supports ordinary C/Swift compilation and ad-hoc signing,
not arbitrary Xcode builds. Explicit modules, Swift macro compilation, SwiftPM
build-tool plugins, Catalyst, and Apple test/run runtimes are rejected. See
[Docker execution](/guide/infrastructure/docker) for configuration and limits.

## Apple Generated Files

`swift_package_build_tools` exposes the `apple_generated_files` provider to
`apple_library`, `apple_application`, `apple_test_bundle`, and `swift_macro`.
The provider contains `label_id`, `generated_files_root`,
`generated_target_name`, `generated_build_role`, `generated_clang_flags`, and `build_tool_manifest`.
The root and manifest are workspace-relative paths; the role is `tools` or
`destination`. Native resolvers also store the package and dependency checkout
paths relative to the workspace and expand them when invoking SwiftPM. Consumers
read the completed planning manifest
after the dependency finishes. They include declared command outputs and
discovered prebuild outputs, not arbitrary plugin scratch files. Sources enter
compilation, headers enter the compiler's search paths and declared inputs, and
resources enter the consumer's resource bundle. Directory resources retain their
basename and contents, even when they contain source-like files.

Macros stage dependency resource bundles beside their host executable.
`transitive_plugin_resource_inputs` carries these paths through library and
framework providers. Swift compilation and dependency scans include them as
inputs because a macro can read its resources while expanding client code.
`transitive_plugin_resource_bundles` supplies dependency bundle descriptors only
to macro implementation tests, without embedding host resources in applications.
`transitive_plugin_framework_search_dirs` and `transitive_plugin_framework_files`
make the macro's dependency frameworks available when compiling those tests.

The synthetic target takes `package_path`, `target_name`, optional
`dependencies`, `per_language_clang_flags`, `traits`, `declares_traits`, `build_role`, `platform`,
`minimum_os`, `sdk_variant`, `configuration`, and `xcode_developer_dir`.
Dependency records are JSON strings keyed by package identity, with an absolute
checkout `path`, the authoritative `pin` record, and exact manifest `locations`.
Only the consuming package becomes a planning root. Local source-control mirrors
and strict lockfile resolution preserve pins without applying root traits to
dependencies. Explicitly empty trait selections disable defaults only for
packages that declare traits. Destination metadata selects the planning SDK and
triple. Names containing `debug` or `development`, case-insensitively, select debug
planning; other configuration names select release.
Host consumers have separate host-platform plans. If SwiftPM emits only its
destination role for a package with no internal macro, consumers use that role
within the isolated host plan. Generated C and C++ sources retain their language's
warning policy, and generated C++ sources add the C++ runtime link dependency.
SwiftPM compiles host tools and evaluates
plugins during a budgeted local action, without building ordinary application
products. Deferred actions preserve each build command's argument vector,
environment, working directory, inputs, and outputs. Planning and command
execution inherit the environment and bypass caching. Native consumers retain
their usual content-addressed actions. The implementation follows
[swift-build's custom task model](https://github.com/swiftlang/swift-build/blob/main/Sources/SWBTaskConstruction/TaskProducers/OtherTaskProducers/CustomTaskProducer.swift).

## Executable And Container Providers

Native binary target kinds can publish the shared `struo_executable` provider.
It carries the executable path, runtime files, operating system, architecture,
architecture variant, and linkage. Consumers depend on that provider instead
of branching on the language that produced the program.

The built-in `oci_layer` and `oci_image` target kinds use
[`oci` as the abbreviation for Open Container Initiative](https://opencontainers.org/).
An `oci_layer` packages native executable providers and source files into a
deterministic filesystem layer, optionally gzip-compressed with `compress` and
extended with `symlinks`. It can also pass through an existing uncompressed
layer archive during incremental adoption. An `oci_image`
assembles ordered layers, runtime configuration, a content-addressed image
layout, and an archive accepted by
[Docker](https://www.docker.com/). Neither needs Docker or any interpreter:
the layout is written by ordinary declared actions after the layers exist.
Both native images and Dockerfile-backed images publish the shared
`container_image` provider.

An `oci_image` can extend a `base` dependency, any `container_image` provider
that exports a layout. The new layers, runtime configuration, and history are
appended to the base image's. `entrypoint` resets an inherited `cmd` unless
`cmd` is also set, and `env`, `labels`, `exposed_ports`, and `volumes` merge
with the base. `tag` and `tags` name the image, one layout entry per name.
An `oci_index` combines single-platform images into one multi-platform
index, rejecting two images for the same platform. An `oci_pull` fetches one
image by content digest into a layout, keeping `platform` (or `all`), so the
result is immutable and cacheable. An `oci_import` extracts an existing image layout archive (`.tar`, `.tar.gz`, `.tgz`) with `tar` and exposes it as an image. An `oci_load` target loads an image archive
into a local engine when run, and an `oci_push` target publishes an image or
index when run, keeping its manifest digest. Setting `sign` on an
`oci_push` signs the pushed digest with cosign. Pull and push use
[crane](https://github.com/google/go-containerregistry/blob/main/cmd/crane/doc/crane.md)
and the Docker configuration for credentials; load uses `docker` or `podman`.

```toml
[[target]]
name = "server_layer"
kind = "oci_layer"

[target.dependencies]
programs = ["server"]

[[target]]
name = "server_image"
kind = "oci_image"

[target.dependencies]
layers = ["server_layer"]

[target.attrs]
tag = "server:latest"
cmd = ["serve"]
env = { LOG_LEVEL = "info" }
working_dir = "/app"
```

When a layer contains exactly one executable, the image uses that executable
as its default entry point. Explicit `entrypoint`, `cmd`, `env`, `user`,
`working_dir`, `stop_signal`, labels, annotations, and exposed ports override
or extend the runtime configuration. Layer metadata defaults to zero for the
numeric owner, group, and modification time so identical inputs produce
identical bytes.

The `dockerfile_image` target kind defaults to `execution_mode = "auto"`, which
translates instructions into separate actions and runs one whole-file BuildKit
action when the Dockerfile uses syntax that cannot be translated or an option
that needs whole-file execution. The provider records the resolved
`execution_mode` and any `fallback_reason`, and the `lint` capability reports a
`whole_file_execution` note naming the reason.
Native project discovery creates an `image` target for each `Dockerfile`. The
Dockerfile's directory supplies its build context. Struo uses the selected
Buildx builder when it supports image-layout exports. When Docker's built-in
builder is the implicit default, Struo provisions and reuses a dedicated
container builder for the current Docker endpoint without changing the
selection. Set `BUILDX_BUILDER` to select a remote builder, or declare a target
to configure a different Dockerfile, context, and caching policy.
Starlark translates instruction boundaries and stage references into separate
actions. Each action consumes declared context files and prior image snapshots,
then produces an [Open Container Initiative image layout](https://github.com/opencontainers/image-spec/blob/main/image-layout.md).
[BuildKit](https://docs.docker.com/build/buildkit/) executes the individual
instruction. `RUN` commands keep their image filesystem, environment, user,
working directory, and shell. Stage-scoped arguments and environment values are
resolved during analysis, following Docker's scope and inheritance rules, and
written into each instruction's definition; an `ARG` default that depends on
the base image's own environment is not translatable. Cross-stage `COPY` and bind mounts declare their source
snapshots as action inputs. Only stages reachable from the selected stage
execute, and archive export is a separate action.
Intermediate layouts preserve filesystem timestamps between instructions;
`source_date_epoch` fixes the image creation time. BuildKit does not rewrite
layers imported from a snapshot, so file timestamps inside the archive reflect
when each instruction ran unless `reproducible_layers = true`, which rewrites
each instruction's layer to `source_date_epoch` as it is exported. Whole-file
mode normalizes the final layers.

Instruction mode requires a running Docker engine with Buildx and nothing
else. Struo provisions
a container builder when the selected builder cannot export image layouts.
That builder cannot see base images stored only in the local Docker image
store. Use whole-file `buildkit` mode with Docker's built-in builder and
`pull = false` for those images, or publish the base image to a registry and
pin its digest.

The `images` dependency role passes `container_image` targets to the Dockerfile
as named build contexts, so `FROM name` and `COPY --from=name` resolve to a
content-addressed layout instead of a registry. The `programs` role passes
native executables the same way, as a directory holding the executable under
its file name. A context is named after its target; `context_names` maps a
target to another name, including a registry reference such as `alpine:3.23`,
which then replaces that reference wherever the Dockerfile uses it and counts as
pinned for `cacheable`. `tag` and `tags` name the archive entries. Builds with a
container or remote builder also export a `layout` that other targets can use.

Instruction execution exposes `layout` and `plan` output groups in addition to
`archive` and `metadata`. The plan records source lines, instruction identities, snapshots,
and advisory diagnostics. Metadata queries expose the parsed instructions and
diagnostics without contacting Docker. Literal copy sources are tracked
individually, together with the destinations of any symbolic links they reach.
Wildcards, variable sources, and context bind mounts retain the full context
input set conservatively. Empty directories in the context are inputs, so a
copied tree keeps them. Generated definitions always exclude
Struo runtime state from the context.

The `lint` capability uses the shared lint provider and emits warnings with
`code`, `target`, `attribute`, source line, and suggested `repairs`. Checks cover
mutable base references and syntax frontends, copy sources missing from the context, package repositories, downloaded pipelines, and
authentication mounts. Findings are advisory, can have false positives, and
never change the explicit `cacheable` decision. Clean results do not prove
reproducibility.

Set `execution_mode = "buildkit"` to delegate the complete recipe to BuildKit
as one action. This mode supports heredocs, `ONBUILD`, `# syntax=` frontends,
a backtick escape directive, multiple declarations in one `ARG`, and extended
argument expressions. It also owns the `export_cache`, `cache_to`, and `caches`
dependency contracts described below. With `execution_mode = "instructions"`,
unsupported syntax fails with the source line and this setting; `auto` switches
to it instead, and lint and metadata queries never fail on such syntax.
Docker and its selected Docker Buildx builder must be reachable when Struo
analyzes a build so the toolchain identity can include the builder driver and
BuildKit version. Metadata and affected-file queries infer context inputs
without contacting Docker.

```toml
[[target]]
name = "service_image"
kind = "dockerfile_image"

[target.attrs]
builder = "container-builder"
tag = "service:latest"
platform = "linux/arm64"
build_args = { MODE = "release" }
```

When `srcs` is empty, Struo infers every local file and symbolic link that the
build context can expose, including hidden paths. It also adds the Dockerfile
and the effective [Docker ignore file](https://docs.docker.com/build/building/context/#dockerignore-files)
automatically. Dockerfile-specific ignore files take precedence over the
context's ignore file, matching Docker behavior.

Inference prunes simple literal ignore paths before walking the context. An
exception with a literal first path component prevents pruning under that
component, not elsewhere. An exception without a known first path component
disables pruning. `**/<name>` exclusions are pruned only when there are no
exceptions. BuildKit applies the remaining rules during the build, so complex
rules can still cause extra rebuilds in Struo.
Workspace runtime directories named `.struo` are always excluded so outputs
never become their own inputs.

Empty directories do not participate in the inferred input set yet. Declare a
placeholder file when a Dockerfile must copy an otherwise empty directory.

Set `srcs` only when a smaller, manually maintained input set is worth the
precision. Struo still adds the Dockerfile and effective ignore file. Dockerfile
actions use an input-only workspace view, so an explicit set must cover every
local context file the build may read.

The rule rejects multiple values in `platform`; one target describes one
exported platform. Selecting `network = "host"` also grants BuildKit's matching
host-network entitlement.

Dockerfile actions are not stored in the Struo action cache by default because
image tags, package registries, and network instructions may change without a
source edit. BuildKit still reuses its own layer cache. Set `cacheable = true`,
`pull = false`, and an explicit `platform` with a container or remote builder
only when every remote input is immutable, such as base images pinned by digest
and network access disabled. Every base image of a built stage must be pinned
by digest; analysis fails otherwise.
Open Container Initiative export requires a Docker Buildx builder that
supports archive export.

When the selected builder supports direct export, both archive formats are
written without loading the image into the Docker engine. The built-in Docker
driver cannot write an archive directly, so Docker output falls back to
loading and saving the requested tag. That compatibility path uses shared
engine state, leaves the loaded image behind, and always bypasses the Struo
action cache. Use a container or remote builder when builds sharing the same
tag may run concurrently.

Set `export_cache = true` to export all intermediate BuildKit layers as a
declared `layer_cache` directory alongside the archive. Struo stores and restores
that directory with the other outputs when action caching is enabled. Another
image target can import it through a `caches` dependency:

```toml
[[target]]
name = "base_image"
kind = "dockerfile_image"

[target.attrs]
execution_mode = "buildkit"
dockerfile = "Dockerfile.base"
builder = "container-builder"
export_cache = true

[[target]]
name = "service_image"
kind = "dockerfile_image"

[target.dependencies]
caches = ["base_image"]

[target.attrs]
execution_mode = "buildkit"
builder = "container-builder"
```

The dependency must enable `export_cache`. Its cache directory is an explicit
input to the consuming action, so it is available in the isolated execution
workspace. Struo stages the build definition with the effective ignore rules
and a final exclusion for runtime directories, so `COPY .` cannot include
imported caches. BuildKit decides which layers match the consuming Dockerfile.
Layer exports include intermediate stages, but do not include the mutable
contents of Dockerfile `RUN --mount=type=cache` mounts.

Use `cache_from` and `cache_to` lists of registry image references to share
layers between independent builders, for example
`cache_from = ["registry.example.com/service:build-cache"]`. Exports use
`mode=max` to retain intermediate stages. Registry publication requires the
builder's registry credentials. `cache_to` cannot be combined with
`cacheable = true` because a Struo cache hit would skip publication.

Select an existing [remote BuildKit builder](https://docs.docker.com/build/builders/drivers/remote/)
with `builder` to execute Dockerfile instructions remotely. The Buildx client
transfers declared context inputs to that worker and returns the archive,
metadata, and optional layer cache to Struo. Remote builder provisioning,
authentication, and worker resource limits are managed outside the target.
Struo budgets the local client process; it does not control the remote worker's
memory budget.

## Lint Target Kinds

A lint target declares the reserved `struo_lint_info` provider and generic
lint capability:

```python
providers = ["struo_lint_info"]
capabilities = [capability("lint", ["default", "lint_results"])]
```

Its `lint_info` record names the analyzer, requested source scope, command,
portable report path, normalized result path, native artifacts, logs, and
execution policy. The report uses
[Static Analysis Results Interchange Format](https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html).
Tool-specific invocation and native configuration remain in the target kind.
The Rust execution and result layers stay ecosystem-neutral.

`struo query module-contract --format json` returns a complete `lint_starter`,
matching target and adapter starters, and a normalized result example. See
[Custom lint target kinds](/reference/modules/linting) for a complete direct
reporter, native report conversion, validation, execution, and cache
verification workflow.

## Script-backed Test Target Kinds

### Fresh Inventory and Coverage Selection

A target kind can declare `capability("test-discovery", ["test_inventory"])`
and return a `test_inventory` provider containing a workspace-relative JSON
output path. Its discovery action must collect the current native inventory,
without relying on a previous test report. The bounded output has this shape:

```json
{"schema":"struo.test_inventory.v1","target":"tests","units":["opaque-unit-id"]}
```

Unit IDs must be unique and match normalized result case IDs. Use an uncached
action for collection when native registration depends on runtime state.
Discovery runs inside the command's resource budget.
The built-in pytest kind uses native collect-only discovery, preserving its
ignore rules and source boundaries without executing test bodies. Collection
errors cannot publish a complete inventory.

The optional `coverage_selection` provider opts a target into coverage history:

```python
"coverage_selection": {
    "inputs": test_and_configuration_paths,
    "tool": collector_name,
    "tool_version": collector_version,
    "platform": platform,
    "configuration": collector_configuration,
}
```

Struo hashes the graph, module implementation, contract, contents of `inputs`,
canonical target and current inventory into a versioned history scope. Include
test sources, data, native configuration and relevant inherited environment
identity. Do not include production-source contents: those are the changes
that coverage selection evaluates. The producer must report complete isolated
per-unit `coverage_evidence` and a separate instrumented-file universe in
`coverage.files`. Aggregate target coverage cannot substitute for unit evidence.
Built-in collectors use these same generic contracts. A collector must not
promote suite or target aggregates to constituent case evidence.
An atomic native invocation can be a unit when discovery, exact execution and
normalized case identity all describe that invocation. Report one observation
for that unit, never one copy for each native case it happens to execute.
Bind test-registration inputs to its scope and require a successful complete
native invocation before reporting complete evidence.

Native integration seeds can forward this opt-in to the test kinds they
generate. Cargo keeps each test crate's own sources as registration inputs;
SwiftPM and Xcode instrument the reachable product dependency closure. Bazel
uses one atomic native rule invocation and requires a fresh build-event result,
complete native JUnit summary and combined LCOV instrumentation. These are
target-kind contracts, not ecosystem branches in the shared selection policy.

`struo query module-contract --format json` returns a complete `test_starter`
for a project-local script-backed test kind, a matching
`test_target_starter`, and a `normalized_test_result_example`. The starter
resolves its host tool, invokes a package-relative adapter directly, declares
all inputs and outputs, and passes exact unit filters from
`ctx["test"]["filters"]`.

A test target declares the `struo_test_info` provider and the generic test
capability:

```python
providers = ["struo_test_info"]
capabilities = [capability("test", ["default", "test_results", "logs"])]
```

Its implementation returns `test_info` with this shape:

```python
{
    "schema": "struo.test_info.v1",
    "target": ctx["label"]["id"],
    "runner": {
        "type": "scripted",
        "display_name": "Script-backed test",
        "metadata": {},
    },
    "command": {"argv": argv, "env": {}, "cwd": "."},
    "outputs": {
        "results": results,
        "logs": [log],
        "native_results": [],
        "coverage": [],
    },
    "listing": {"supported": True, "strategy": "normalized_results"},
    "filtering": {"case_filtering": "runner_args"},
    "sharding": {"supported": True, "granularity": "file"},
    "retries": {"supported": False, "default_attempts": 1},
    "execution": {
        "cacheable": True,
        "timeout_ms": None,
        "run_from_workspace_root": True,
    },
    "labels": [],
    "metadata": {},
}
```

The built-in pytest, Ruby Specification, Minitest, Vitest, and Jest runners
provide a private `HOME` below their test output directory, including the batch
directory for batched execution. It resolves to an absolute path at execution
time through `execution_path`, so tools can expand `~` without embedding a
checkout location in the action identity. Explicit `env` values take precedence
over inherited values and these defaults.

The built-in Vitest and Jest kinds default to `unit = "case"`, which requires
unique file and full-name identities for exact selection. An unfiltered run
with duplicate identities falls back to one `<target>::suite` result and
retains all assertions in its native JSON output. Explicit `unit = "suite"`
always uses this whole-target mode. Native assertion counts are exposed in
`runner.metadata.native_summary`. Suite mode disables listing, filtering, and
sharding; native failures still fail the suite. Explicitly filtered runs reject
duplicate identities rather than silently broadening the selection.

Normalized results may set the optional boolean `selection_supported` to
`false` when the observed inventory cannot be selected exactly. Manifest
derivation then restricts listing and sharding to unsupported, filtering to
`unsupported`, and granularity to `target`. The scheduler keeps the entire
target as one batch. Omission preserves the provider's declared capabilities;
`true` cannot enable capabilities the provider does not declare. This
restriction is retained with cached results and participates in manifest
identity, without changing action identity based on test output.

The built-in pytest kind uses native directory collection restricted to its
declared source files. Native ignore rules run before exact case selection,
so filtered execution cannot re-include a module ignored by `collect_ignore`.
Configuration discovery uses the declared source paths before directory
collection, preserving package-local settings. The source boundary wraps native
ignore hooks, so a hook returning `False` cannot admit undeclared test files.
Declare collection configuration, including nested `conftest.py` files, in
`config` or `data` to keep discovery and action inputs complete.

Mix tests preserve the original package cwd by default. The explicit
`elixir_test.staged_workspace` option, also exposed as
`mix_workspace.test_staged_workspace`, prepares a fresh private cwd from declared
files and copied native application trees. It retains compiled source locations,
rejects symbolic links and shell setup, and is not a security sandbox.
The shared Kotlin and Android JVM runner reports method- and class-level
`org.junit.Ignore` and `kotlin.test.Ignore` annotations as skipped without
initializing ignored suites or invoking ignored methods. Public inherited test
methods run on concrete suites, with overridden methods selected once. Existing
non-public methods declared on the concrete suite remain discoverable.

`kotlin_jvm_library`, `kotlin_jvm_binary`, and `kotlin_jvm_test` also accept
Java-only `srcs`, compiling them directly with `javac`. When a target mixes
Java and Kotlin, `kotlinc` reads the `.java` files for symbol
resolution, then a separate `javac` action compiles them against the Kotlin
class tree, a tree copy merges both trees, and `write_archive` packages
libraries as deterministic ZIP archives. Each step is a declared,
cacheable action. A `kotlin_jvm_test` with only Java sources runs `javac`
directly and discovers tests from its output. `java_import` exposes prebuilt
archives through the same `transitive_compile_jars` and
`transitive_runtime_jars` fields as other Java library providers. Absolute host
archives are snapshotted with `materialize_host_file`, so cache identity
follows their contents.

`kotlin_jvm_library.manifest` optionally supplies a package-relative JAR manifest.
`resource_dirs` packages the contents of package-relative directories at the
JAR root. `versioned_java_sources` maps Java releases to source globs. Each
group compiles against the base class tree with `javac --release` and lands
under `META-INF/versions/<release>` in a multi-release JAR. Set the base
release with `jvm_target` rather than a compiler-level override in `javac_opts`.
Resource directories cannot contain symbolic links, a manifest, or entries
under `META-INF/versions/`. `affected-tests` retains the declared resource
roots and source globs so deletions still select consumers. Kotlin JVM
per-test coverage does not support first-party multi-release JARs.
These attributes use a declared classes tree and a separate archive action
with fixed timestamps. The `jar` attribute overrides the JDK archive tool.
Without these attributes, the existing archive path is unchanged. Kotlin JAR
packaging and Android JAR/AAR packaging and APK additions use fixed ZIP
timestamps with JDK 17 or newer.

Android target kinds discover installed release SDK platforms with integer or
major/minor versions, including API 37.0. Automatic selection compares these
versions numerically and excludes preview and canary platforms. An explicit
`compile_sdk = 37` uses the integer platform when installed, otherwise the 37.0
platform. Resource linking still uses the integer API level for the default
target SDK, and action cache identities include the selected platform version.

`kotlin_jvm_test.test_framework` and `android_local_test.test_framework`
default to `reflection`. Set either to `junit4` for native JUnit 4 lifecycle,
rules, assumptions, expected exceptions, and `@RunWith` dispatch, including
parameterized and Robolectric runners. Supply JUnit and its dependencies through
runtime dependency providers or Android's explicit classpath attributes. The
generated runner compiles against that classpath, with package-relative jars
declared as action inputs. Native outcomes retain per-case normalized results
and exact class or method filtering, including parameterized case names.
Aggregate suites own their child classes instead of rerunning them independently;
class-only suite filters select their descendants, and malformed annotated test
methods surface as native initialization failures. A class-level `@Ignore`
expands to one skipped case per test method or parameterized case. Existing convention-based
test behavior is unchanged. Prepare custom-runner SDK and configuration inputs
explicitly; undeclared runtime downloads are not covered by the action cache.
Both test kinds also accept `junit5`, which runs every JUnit Platform
engine on the runtime classpath through the Platform launcher, which must be
declared there. Parameterized and dynamic invocations report as
`Class.method[n]`, and class-level failures as `Class.classMethod`.

Nx output declarations describe potential paths or patterns, not required
products. Runnable tasks cache a declared snapshot and manifest of existing
matches, then restore them through deferred copy actions. Missing matches are
valid; ordinary action outputs remain required. The resolver traverses
task-less upstream projects, runs package scripts from their project directory,
and honors command argument forwarding. Generated `node_modules/.vite` caches
are excluded from task inputs. Plugin executors remain unsupported.

`cmake_project` and `cmake_test` bypass native configure/build caching because
CMake can select external compilers and toolchains outside declared inputs.
Product staging remains content-addressed. `cmake_test` rejects relocated
execution and runs tests uncached. Its optional `test_targets` selects explicit
native CMake targets through `cmake --build` instead of CTest. Empty defaults to
CTest with `--no-tests=error`; there is no automatic fallback. Both modes report
one normalized suite and retain logs. Only CTest declares native JUnit results;
custom targets own discovery and test exit status. Its positive `timeout_ms`
bounds the suite and retains normalized failure on timeout. Case listing,
filtering, and sharding are unsupported. Its
declared job count also bounds nested CMake builds and reserves the corresponding
action resources.

Native CMake discovery lists project-defined interface libraries reported by the
File API as logical `cmake_target` nodes. They expose names and types, not link
providers or source ownership. CMake 4.5 or later is needed to discover interface
libraries without sources.

The provider may also return `test_discovery_inputs`, a list of
workspace-relative files whose contents can change discovered unit
identifiers. Struo fingerprints those files before reusing a manifest. When the
field is absent, Struo conservatively fingerprints the provider's complete
`affected_inputs` list. Use `affected_input_patterns` for workspace-relative
globs that select affected tests even after an input is deleted. Keep concrete
files and directory roots in `affected_inputs` for portable fingerprints.

For location-independent portable replay, a provider may also return
`portable_test_configuration`, an object containing all resolved configuration
and environment that can change discovery, plus semantic tool version or
toolchain identities. The shared `_portable_test_configuration(ctx,
tool_attributes, tool_identity, env)` helper includes source patterns and every
target attribute except the explicitly named tool-location attributes. Include
resolved inherited environment values in `env`. Do not omit behavior-changing
attributes or replace tool identity with a display label. Only installation
locations may be excluded; workspace-owned runner programs and dependencies
must remain declared inputs. Struo also binds dependency inputs, source contents
(following symbolic links), the effective workspace configuration, and loaded
module implementations. Without this object, replay binds complete target and
provider metadata and does not guess which host paths are irrelevant.

The latest complete discovery records a separate portable fingerprint. Portable
export falls back to a whole-target batch when that binding is absent or stale.
Filtered execution never refreshes complete discovery. Workers validate the
exported inventory and full batch partition before selecting assigned IDs;
file fixtures cannot be subdivided through portable replay. See the
[portable execution contract](/guide/graph/testing#replay-saved-plans-on-ci-workers).

The adapter writes [JavaScript Object Notation](https://www.json.org/json-en.html)
results below the target test directory. When `ctx["test"]["batch_id"]` is
present, the adapter must add `batches/<batch_id>` to that directory before
declaring its result, log, and native-result paths. This prevents concurrent
batches of one target from overwriting each other. Struo merges the batch
records into the target's canonical result after the schedule completes.

```json
{
  "schema": "struo.test_results.v1",
  "target": "tests/example",
  "runner": {"type": "scripted", "metadata": {}},
  "status": "passed",
  "summary": {
    "total": 1,
    "passed": 1,
    "failed": 0,
    "skipped": 0,
    "flaky": 0
  },
  "cases": [{
    "id": "tests/example::case-name",
    "name": "case-name",
    "suite": "tests/example",
    "status": "passed",
    "attempts": [{"status": "passed"}],
    "runner_metadata": {}
  }],
  "artifacts": {"logs": ["<declared-log>"], "native_results": []}
}
```

Case identifiers are stable target-qualified semantic names. Declare
`case_filtering = "runner_args"` only when every requested identifier is
translated exactly into the native runner invocation. For a nonempty exact
request, normalized `cases` must contain exactly the requested IDs, each once,
and `summary.total` must equal the observed case count. Reporting additional
cases is not accepted as successful exact filtering. Parameterized cases need
distinct discovered IDs; setup diagnostics belong in runner metadata or
artifacts, not additional case identities. Otherwise declare `unsupported`.

Set `sharding.supported` only when exact filtering and batch-isolated outputs
are both implemented. `granularity = "file"` groups all discovered cases with
the same `file` value into one batch. `granularity = "case"` creates one batch
per stable unit. `granularity = "target"`, an absent manifest, or a stale
manifest keeps the whole target as one batch. Batch identity depends on the
target and semantic unit identifiers, not the worker count.

A failed or incomplete runner exits unsuccessfully and writes a
matching failed result when possible. A successful host process status must
never turn a runner crash or missing successful terminal record into a pass.
Struo validates this complete record before it derives discovery data or marks
a scheduled batch as successful. A malformed runner, summary, attempt, or
artifact record fails an exact batch instead of being accepted as partial
evidence. A successful exact batch also requires a completed execution record,
a passing result status, no reported failing cases, and a batch-owned result
path. For exact requests, use the shared `_test_output_dir(ctx)` helper for
results and their companion artifacts. It selects
`<build_dir>/test/batches/<batch_id>` when `ctx["test"]["batch_id"]` is set and
`<build_dir>/test` otherwise. Explicit unit requests require this isolation even
when automatic sharding is disabled. A nonzero process exit always fails
regardless of existing result files.
Whole-target runners may omit normalized results, but they cannot advertise
exact execution without them.

A complete-target plan must cover every unit in the current manifest with
non-overlapping batches. Explicit unit and batch requests intentionally cover
only their requested scope and never replace complete discovery. The adapter
owns inventory completeness: declared discovery inputs must include every
input that changes test registration, and failed or incomplete collection must
not be reported as a successful complete run.

## Authoring Target Kinds

Keep ecosystem behavior within its target kind. A target kind can understand a
compiler, package manager, binary format, or platform naming convention while
still exposing the same target schema, action, and provider contracts as every
other kind.

Provider records are the cross-target kind contract. Prefer small, typed,
documented fields such as output paths, transitive inputs, flags, and
metadata. Avoid making consumers branch on a dependency target kind.

### Artifact providers

Expose `capability("artifact", ["default", "artifact"])` and declare the
`struo_artifact_info` provider to support export and publication. Return:

```python
{
    "artifact_info": {
        "schema": "struo.artifact_info.v2",
        "automatic_publication": False,
        "artifacts": [{
            "name": "product",
            "payloads": {"content": {"path": output, "media_type": "application/zip"}},
            "interfaces": {},
            "selectors": {"os": "linux", "arch": "aarch64"},
        }],
    },
}
```

Each payload must be an exact declared output file inside the workspace,
including after symlink resolution. Package directories with `write_archive`.
A payload declared with `"optional": True` is left out of the exported
artifact when its output file is empty, and so is every top-level interface
`spec` entry whose key ends in `_payload` and whose value is that payload's
name. Use it for content an action
planner only discovers while it runs, such as an application icon, and write an
empty file when there is none. An interface's own `payload` must not be
optional.
Artifact and payload names use 1 to 128 ASCII letters, digits, dots,
underscores or hyphens. A provider exports 1 to 128 artifacts, each with 1 to
128 payloads and at most 32 interfaces and 32 selectors. Provider metadata
and each exported metadata document are limited to one mebibyte.

The built-in `artifact`, `apple_application` and `android_binary` kinds export
one member named `product`. Native target names do not become restricted
artifact identifiers.

`automatic_publication` defaults to `False`. Setting it to `True` approves the
entire exported closure, not one interface or payload, for opted-in build
publication. It requires `struo.artifact_info.v2`; v1 remains accepted without
automatic approval and rejects `automatic_publication = True`. Producer approval
does not authorize a destination. Workspace `publish_on_build` policy and local
authorization through `struo artifact publish <target> --allow-on-build` are also
required for remote build publication. Explicit export and publication remain
available without producer approval for automatic publication.

Interfaces map namespaced versioned identifiers to
`{"payload": "content", "spec": {...}}`. The payload must exist. Unknown
interfaces are retained without executing anything. The producer validates
contract semantics, including runtime closure and platform compatibility.
Selectors are explicit variant facts, not inferred from names or workers.

Declare packaging actions only for `ctx["capability"] == "artifact"` when
ordinary builds should not create distributable packages. Publication runs
outside the cached action graph, including when packaging is a cache hit.
Build publication starts only after all requested builds succeed. A remote
receiver retains the set, all member manifests and all payloads. Publication
intent and verified receipts are separate from immutable artifact identity.
See [Artifacts](/guide/infrastructure/artifacts) for content
identity, consumer responsibilities, configuration and adapter limits.

Use `toolchain_identity` for tool versions, resolved compiler paths, platform
tool selection, generated file contents, and other non-source inputs that
should invalidate cached actions. Do not log secrets or place secrets in
arguments, provider records, or action metadata.

When adding a public target kind, make it discoverable through `struo query
target-kinds` and `struo query schema`, provide at least one starter example,
and keep the schema, docs, and examples in sync.
