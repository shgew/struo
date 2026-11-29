# `javascript_dependencies`

Expand a frozen native JavaScript lockfile into content-pinned package fetches
and one `node_modules` layout per workspace member.

This graph-owned kind replaces the earlier whole-install JavaScript target.
It never dispatches to `npm ci`, `pnpm install`, Yarn install or Bun install.
The separate [`react_native_dependencies`](/reference/prelude/react_native_dependencies)
kind retains native installation for React Native and Hermes.

```toml
[[target]]
name = "dependencies"
kind = "javascript_dependencies"
```

Declare this target beside the workspace's `package.json`. Set the `lockfile`
attribute if the workspace contains more than one lockfile. The supported
formats are pnpm v9, npm v2/v3, Yarn Classic, Yarn Berry metadata v6/v8/v10,
and Bun text v1/v2. Berry requires a committed cache and a `node-modules` or
`pnpm` linker.

Building this target fetches and assembles all workspace members. To start a
build without waiting for unrelated members, depend on the generated member
layout instead. The root layout is `node_modules`; use `struo query targets`
to find other members.

[`javascript_build`](/reference/prelude/javascript_build) consumes the generated
member layout, not this aggregate dependency target. The portable
`javascript-locked-package` starter demonstrates the root `node_modules` target.

Native-installer attributes `allow_network`, `install_args`, `package_manager`,
`package_manager_executable`, `package_manager_files`, `package_json`, `npmrc`
and `node` are unsupported on this owner. Supplying one produces an actionable
`javascript.native_install_attribute` diagnostic rather than ignoring it or
falling back to an installer. Use the root `package.json`, `lockfile`, and the
supported native configuration files. Select Node on the build or layout target.
Lifecycle/native builds, local `file:` and Git dependencies remain unsupported
on this graph path.

The experimental deferred-graph integration also supports pnpm, npm, Bun, Yarn Classic and Berry
registry resolution without a preexisting lock:

```toml
[[target]]
name = "dependencies"
kind = "javascript_dependencies"
[target.attrs]
lockfile = "pnpm-lock.yaml"
resolution = "update"
metadata_generation = "refresh-1"
```

For Yarn Classic, set `lockfile = "yarn.lock"`. Classic workspaces use native
compatible version ranges to link local members, not the `workspace:` protocol.
For npm, set `lockfile = "package-lock.json"`. Updates preserve version 3;
version 2 locks remain available in frozen mode. Existing compatible positions
and pins are retained. New packages use nested positions rather than global
hoisting, so unrelated members can settle independently.

For Bun, set `lockfile = "bun.lock"`. Updates preserve native text lock v1/v2
tuples and compatible positions. New choices use nested positions. Peers,
bundles, overrides, package extensions, catalogs, patches, trusted lifecycle builds, dependency-class
collisions and prerelease ranges fail explicitly; exact prereleases and tags
are supported. Update mode rejects installation configuration in `bunfig.toml`.

Each metadata generation identifies an authorized registry refresh. Reuse it
to replay cached observations, including from a remote cache; change it to
request fresh metadata. Version selection and native lock encoding run in
Starlark. The proposed lock is a build output of `js.lockfile`, never an
implicit source write. Independent member closures become runnable before
unrelated members finish resolving.

For Berry, use `packageManager: "yarn@4.19.0"`, a `node-modules` or `pnpm`
linker, `compressionLevel: 0`, and set `berry_yarn` to the installed Yarn
4.19.0 CLI JavaScript file. Struo selects npm/workspace descriptors in
Starlark. It uses Yarn only to encode each integrity-verified archive into
the native cache ZIP and checksum. Updates preserve metadata version 10;
frozen mode also reads versions 6 and 8. Berry update mode rejects peers,
platform conditions, package extensions and installation overrides.

Registry observations require a cache provider with atomic conditional
creation. Local caches and shared filesystem object stores support this
contract. HTTP and Tuist cache providers currently reject these observations;
they remain usable for frozen, integrity-pinned package acquisition. Builds
emit a source proposal with exact manifest/configuration preimages and
workspace discovery guards. Apply it explicitly with `struo edit sources`;
neither builds nor cache restoration write native source locks.

This path does not support every native resolution option. Yarn Classic updates
reject contextual peers, `resolutions`, flat mode, `nohoist`, installation configuration
overrides and Yarn configuration files. Only public registry mappings are
accepted in its `.npmrc`. npm also rejects peers, overrides, `acceptDependencies`,
`devEngines` and bundled packages.
pnpm updates reject hook files/configured hook paths, disabled `autoInstallPeers`,
enabled `linkWorkspacePackages` or `preferWorkspacePackages`, and unsupported
peer/link policies in workspace YAML or `.npmrc`. Retained nondefault peer
settings are rejected too. Adding a hook after resolution invalidates source
publication, so an earlier proposal cannot bypass the hook policy.
Unsupported sources, patches and lifecycle builds are rejected instead of
delegated to a native resolver, including Yarn Classic's root `prepublish` hook.
If a retained Yarn version disappears from refreshed registry metadata, update
mode fails explicitly instead of changing the pin. Its existing frozen lock
remains usable.
See the
[JavaScript workspace contract](/reference/modules/#javascript-workspace-builds)
for limits, layout behavior and cache semantics.
