# Turborepo Workspaces

Build and test an existing Turborepo workspace with Struo: it reads packages and `turbo.json` tasks, then caches each task and runs it locally or remotely without `turbo run`.

You do not translate anything into `struo.toml`. Turborepo stays the source of
truth for packages, tasks, and `dependsOn`; Struo schedules and caches the
work.

## Prerequisites

Struo reads workspace manifests and Turborepo 2 configuration itself. It does
not invoke `turbo query` or `turbo run --dry` while loading the graph, and a
Turbo installation is not required for graph inspection. Node.js is used to
read environment variable names and to run task scripts:

```sh
node --version
```

Install task dependencies with your package manager (`npm install`,
`pnpm install`, `yarn install`, or `bun install`) before building or testing.
Keep Turbo pinned when using it to compare the derived graph with the native
task graph. Native Turbo is a compatibility reference, not a loading fallback.

On Linux and macOS, pnpm's default executable shims embed the install path.
For cache sharing across checkouts, install with
`npm_config_prefer_symlinked_executables=true pnpm install` in each clean
checkout. This does not make task outputs that embed absolute paths portable.

## Start from an existing project

### Inspect the derived graph

From the directory that contains `turbo.json` or `turbo.jsonc`, check the
match and list the targets:

```sh
struo query workspace
struo query targets --kind turbo_task
```

These commands do not write a `struo.toml`. Struo emits one target per package
and task pair, named `<package>__<task>`: `turbo_test` for tasks named `test`
and `turbo_task` for the rest. Characters other than letters, digits, and
underscores become underscores, so `@acme/ui#build` becomes `_acme_ui__build`,
and root tasks such as `//#format` become `root__format`. Dependencies follow
the configuration's `dependsOn`: `^task` selects direct workspace dependencies,
`task` selects a task in the same package, and `package#task` selects an
explicit package task.

Workspace membership comes from `pnpm-workspace.yaml` for pnpm and from
`package.json` workspaces for npm, Yarn, and Bun. Package names, aliases,
catalogs, package paths, version ranges, and package-manager workspace-linking
settings determine which dependencies are internal. A plain version range that does
not match a local package stays external. Root tasks require `//#task` entries;
a root script alone does not register a workspace task.

Dependency edges follow Turbo's graph rules, not package-manager installation
validation. When workspace linking is enabled, a `file:` or `link:` dependency
uses the declared package name when its path stays within the workspace, even
if that path names another package.
The `workspace:` protocol does not check version compatibility. Its supported
aliases select by name; path references try the consuming package first, then
the workspace root, with normalized paths. Missing workspace aliases or paths
remain external and do not produce a graph error.

Package `turbo.json` and `turbo.jsonc` files extending `["//"]` inherit root
task definitions. A package-qualified root definition replaces its generic
definition; package overrides then merge individual fields. Arrays replace
inherited arrays unless they contain `$TURBO_EXTENDS$`, and task-level
`"extends": false` starts a fresh definition. Both JSON comments and trailing
commas are accepted. The `globalConfiguration` future flag supports `global`
inputs, environment variables, and pass-through variables; global inputs join
each task's input patterns. The `affectedUsingTaskInputs` flag is also accepted.

### Build a task

```sh
struo build web__build
```

The first run is a cache miss and executes the script. A second run with
unchanged inputs is a cache hit and restores the task's outputs without
rerunning it. Targetless `struo build` and `struo build turbo` select every
`build` task and its prerequisites, like `turbo run build`. To run another
task with `struo build`, name its target explicitly.

### Run tests

```sh
struo test
```

Each package's `test` task becomes one cacheable suite. Struo records the
script's exit status, duration, and log.

## Choose which tasks to include

By default Struo emits the `build`, `test`, and `lint` tasks, plus every task
they depend on. Task names that no package defines are skipped. Tasks without
a script, such as transit nodes, do not become targets; their dependents depend
directly on the runnable tasks behind them. Persistent and interactive tasks,
such as `dev`, are left out.

To change the selection, declare a
[`turbo_workspace`](/reference/prelude/turbo_workspace) target and set
`targets`. An empty list includes every task:

```toml
[[target]]
name = "turbo"
kind = "turbo_workspace"
srcs = ["turbo.json", "package.json"]

[target.attrs]
resolver_inputs = ["turbo.json", "package.json", "**/package.json"]
targets = ["build", "test", "lint", "typecheck"]
```

Set `graph_file` to an explicitly reviewed snapshot to load the graph without
Node.js. The snapshot is a JSON object with `packages`, the
package items from `turbo query`, and `dry`, the output of
`turbo run <tasks> --dry=json`. This is an explicit alternate input, never an
automatic fallback when configuration is unsupported. Regenerate snapshots
when their source manifests change.

## How tasks run

Struo runs each package script itself, from the package directory, in a POSIX
shell on Linux and macOS or `cmd.exe` on Windows. It never calls `turbo run`.

Turborepo `outputs` are treated as cache patterns, not required products.
Struo caches the paths that exist after a run, honoring `!` negations and
`$TURBO_ROOT$`, and restores them to the same place. A task with
`"cache": false` runs on every build and its outputs are not restored.

## Inputs and environment

Turbo hashes files to decide when to rerun a task, but the task reads whatever
is on disk. Struo instead declares exactly what each task receives, so the
task can also run on a fresh remote machine. A package task receives:

- every file in its package and in the workspace packages it depends on,
  except declared outputs, `node_modules`, `.turbo`, and untracked files git
  ignores, as turbo hashes them. Committed files stay inputs even when an
  ignore rule matches them, and so do files the task's turbo.json `inputs`
  name, such as `.env*`, `$TURBO_ROOT$/.env`, or every file in a named
  directory such as `generated`. `{a,b}` alternatives expand as in turbo.
  An `inputs` glob outside the workspace is dropped, so a change there does
  not rerun the task. When git cannot read the checkout, ignored files stay
  inputs too
- `package.json` in each package above, even when a task lists it as an
  output because the task regenerates it. Manifest inputs may follow relative
  file links within the workspace, but not directory links, and linked
  manifests are not supported as restorable outputs
- the root `package.json`, lockfiles, `turbo.json`, `.npmrc`, root
  `tsconfig*.json` files, and the files from `globalDependencies`
- the installed `node_modules` of the workspace root and of those packages,
  without tool scratch and cache directories (`.cache`, `.nitro`, `.vite`,
  `.vite-temp`, `.vitest-cache`) or pnpm's install bookkeeping
- the outputs of the tasks it depends on, transitively

A root task receives the whole workspace. Turbo's task `inputs` setting does
not narrow these sets. A task that reads an untracked, git-ignored file its
`inputs` do not name does not receive it on a remote worker.

Generated targets' source lists also omit untracked files that Git ignores,
so these files do not change `struo query graph-fingerprint`.

An output pattern rooted at the package directory that a negated output of
the same task carves into, such as `*/**` beside `!src/**`, is not excluded
from inputs, so the package's sources stay inputs. An output under its own
directory, such as `.next/**` beside `!.next/cache/**`, is excluded whole.

Like `<package manager> run`, a task runs its `pre<task>` script before it
and its `post<task>` script after it, each in its own shell, when the
workspace's package manager does: npm unless `.npmrc` sets `ignore-scripts`,
Bun, Yarn 1, and pnpm 9 or later unless `enable-pre-post-scripts` (or
`enablePrePostScripts`) says otherwise. pnpm skips a hook the script already
runs itself. Yarn 2 or later does not run them. When
`node_modules/.pnpm/node_modules` exists, tasks get it as `NODE_PATH`, as
pnpm's `.bin` shims do.

Environment variables follow turbo's strict mode: a task receives the
variables in its `env` and `passThroughEnv`, the global forms of both, and the
variables turbo matched through wildcards and framework inference. Their
values are part of the cache key.

Tasks do not inherit your shell's `PATH`, so changing it does not invalidate
the cache. Their `PATH` holds the `node_modules/.bin` directories from the
package up to the workspace root, the directories of Node.js and of the
workspace's package manager, and the system directories, so scripts such as
`pnpm with-env next build` still work. To use a tool installed elsewhere, list
`PATH` in `passThroughEnv`. `HOME` is not passed either; list it in
`passThroughEnv` when a task needs it.

## Run tasks remotely

Each task is one action with declared inputs and outputs, so
`struo build --remote` can send uncached tasks to a configured execution
provider:

```sh
struo build --remote --compute workers web__build
```

Struo keeps scheduling and caching on your machine and sends each task's
inputs, including installed dependencies, to a fresh worker. The worker image
must provide Node.js, and the package manager when scripts call it, at the
same paths as your machine.

## Keep Turborepo authoritative

When you edit `turbo.json`, add a package, or change a script, Struo picks up
the change on the next graph load. Your package manager
still installs dependencies and updates lock files.

## Limitations

- Unsupported configuration produces a structured `turbo.unsupported`
  diagnostic with the affected attribute and a repair, not an approximate
  graph. Unsupported cases include root configuration inheritance,
  package configuration inheritance other than `["//"]`, nonempty `with`
  sidecar tasks, structured task inputs, custom task commands, loose
  environment mode, unknown future flags, escaped environment wildcards,
  workspace extglobs and unsupported dependency ranges. A single-package
  project without workspace declarations needs explicit root-task
  configuration or a reviewed snapshot.
- Cyclic package or task dependencies, missing task definitions, duplicate
  package names, and dependencies on persistent tasks are diagnosed. Task
  execution and dependency installation remain separate from graph loading.
- Test suites do not support case listing, case filtering, or sharding.
  Individual assertions are not imported; native output stays in the log.
- Turbo's task `inputs` do not narrow what Struo hashes, so a change can rerun
  more tasks than turbo would.

## Target kinds

- [`turbo_workspace`](/reference/prelude/turbo_workspace): the workspace seed
  and its `targets` and `graph_file` attributes.
- [`turbo_task`](/reference/prelude/turbo_task): one package task.
- [`turbo_test`](/reference/prelude/turbo_test): one package's test suite.

## Next steps

- [Nx](/guide/graph/nx): the same workflow for Nx workspaces.
- [Remote execution](/guide/infrastructure/remote-execution): configure the
  provider behind `--remote`.
- [Testing and scheduling](/guide/graph/testing): plan affected tests and
  replay them on CI workers.
