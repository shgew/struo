# `javascript_dependencies`

Install a JavaScript CLI, library, or workspace from a lockfile without requiring
React Native or Hermes. Use this target as the dependency of a
[`javascript_build`](/reference/prelude/javascript_build). For builds that also
need native module metadata, use
[`react_native_dependencies`](/reference/prelude/react_native_dependencies).

```toml
[[target]]
name = "Dependencies"
kind = "javascript_dependencies"

[target.attrs]
resolver_inputs = ["package.json", "pnpm-lock.yaml"]
allow_network = true
```

Struo selects npm, pnpm, Yarn, or Bun from `packageManager` or the supplied
lockfile unless you set `package_manager` and `lockfile` explicitly. It runs a
frozen install, such as [npm `ci`](https://docs.npmjs.com/cli/commands/npm-ci)
or [pnpm `install --frozen-lockfile`](https://pnpm.io/cli/install), in a private
tree. Successful installations can be restored through the Struo cache.

- `resolver_inputs` supplies the package manifest, lockfile, and any declared
  package-manager configuration to graph resolution. Use `package_json` for a
  nonstandard manifest path.
- `npmrc` and `package_manager_files` declare configuration to copy into the
  private tree. Do not include credentials in these files.
- `srcs` declares files the install reads, including member manifests, local
  dependency files, patches, and input files for install scripts.
- Declare `pnpm-workspace.yaml` in `package_manager_files` and
  `resolver_inputs` for a pnpm workspace. Otherwise the install and build
  invocations skip workspace discovery; nested pnpm calls in scripts are still
  the project's responsibility. On Unix, Struo asks pnpm to
  [prefer symlinked executables](https://pnpm.io/settings#prefersymlinkedexecutables)
  so installed bins normally do not embed the checkout path.
- pnpm's `syncInjectedDepsAfterScripts` is not supported. It needs mutable
  install metadata that Struo leaves out of the cached installation tree.
- `allow_network` defaults to `false`. Set it to `true` for an install that
  needs to fetch packages.
- `node` and `package_manager_executable` override executable lookup.
  `install_args` passes additional arguments to the frozen install command.

The target exposes `javascript_dependency_set` and the `node_modules` build
output group. Retrieve a runnable offline npm example with:

```sh
struo query example javascript_dependencies javascript-locked-package --format json
```
