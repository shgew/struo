# `react_native_dependencies`

Graph-owned locked JavaScript dependencies for React Native.

## Description

Reads the root `package.json`, one native lockfile, and an optional normalized module snapshot. Supported registry packages become individual content-verified fetch targets. Each workspace member receives a dependency layout. This target consumes the layout selected by `member`, defaulting to the root. A consumer does not acquire unrelated members' packages.

The target retains the `javascript_dependency_set` and `react_native_dependency_set` providers used by JavaScript builds, Metro, Codegen, autolinking and native application targets. It does not invoke `npm ci`, `pnpm install`, `yarn install`, or `bun install`.

| Package manager | Supported lock |
| --- | --- |
| npm | `package-lock.json` versions 2 and 3 |
| pnpm | `pnpm-lock.yaml` version 9 |
| Yarn Classic | `yarn.lock` version 1 |
| Yarn Berry | `yarn.lock` with committed supported cache archives and the `node-modules` linker |
| Bun | Text `bun.lock` |

Package selection and layout follow the supported [JavaScript dependency graph](/reference/prelude/javascript_dependencies) contract. The layout uses relative executable links rather than checkout-specific pnpm shims. Installer state files and tool caches are not installation products.

## Attributes

| Attribute | Type | Default | Description |
| --- | --- | --- | --- |
| `member` | string | empty | Workspace member directory; empty selects the root |
| `package_json` | string | `package.json` | Only the root manifest is supported |
| `package_manager` | string | `auto` | `auto`, `npm`, `pnpm`, `yarn`, or `bun`; must match the selected lock |
| `lockfile` | string | detected | Native lockfile beside the root manifest |
| `modules_snapshot` | string | none | Normalized native-module snapshot |
| `resolver_inputs` | list of strings | `[]` | Include the root manifest, lockfile and optional module snapshot |

Underscore-prefixed attributes are resolver-owned. Native installation overrides, including `allow_network`, `install_args`, `package_manager_executable`, `package_manager_files`, `npmrc`, and `node`, are unsupported and rejected. Configure supported registry mappings in the root `.npmrc` instead. Graph fetch actions use Struo's cache and execution infrastructure rather than a package manager's offline cache.

Declare sibling workspace source files in this target's `srcs` or the consumer's `srcs`. Consumers overlay those files on the selected dependency layout. Generated target names are scoped to this dependency owner, so separate React Native providers can select different members without colliding.

## Limits and lock updates

Dependency lifecycle scripts use the shared [graph-owned lifecycle contract](/reference/prelude/javascript_dependencies/#dependency-lifecycle-builds), including native authorization, dependency ordering and generated package outputs. Lifecycle execution is uncached because arbitrary runtime tool inputs are not completely modeled. Root/workspace hooks, implicit node-gyp builds, patched packages, local directory and Git sources, private registry authentication, unsupported peer policies and native hoisting extensions remain unsupported. They fail explicitly. There is no fallback installer and no claim that an existing React Native application's complete native toolchain is supported merely because its lockfile can be read.

This target consumes a frozen lock. For graph-owned dependency updates and explicit native lock publication, use [javascript_dependencies](/reference/prelude/javascript_dependencies) in update mode and apply its guarded source proposal with `struo edit sources`. Then load the React Native target from the published lock. Updating JavaScript dependencies does not update CocoaPods or Gradle locks.

## Example

```toml
[[target]]
name = "Dependencies"
kind = "react_native_dependencies"

[target.attrs]
lockfile = "pnpm-lock.yaml"
modules_snapshot = "react-native-modules.json"
resolver_inputs = ["package.json", "pnpm-lock.yaml", "react-native-modules.json"]

[[target]]
name = "Library"
kind = "javascript_build"
deps = ["Dependencies"]
srcs = ["package.json", "src/**/*"]

[target.attrs]
script = "build"
outputs = ["lib"]
```
