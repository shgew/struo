# Bazel Remote Execution API

Use any service that speaks the Bazel
[Remote Execution API](https://github.com/bazelbuild/remote-apis) (REAPI) as
Struo's shared cache, its remote execution fleet, or both. Examples include
bazel-remote, NativeLink, BuildBuddy, EngFlow, Buildbarn, and Buildfarm.

Every machine keeps its local cache, consults the service on a local miss, and
publishes new results to it. With execution enabled, Struo uploads only the
inputs the service's CAS is missing, runs each uncached action there, and reads
the outputs back by digest.

## Capabilities

| Capability | Support |
| --- | --- |
| Shared cache | Yes |
| Remote execution | Yes, on services that implement the REAPI `Execution` service |
| Artifact publication | No |
| Project setup | Manual [configuration](#configuration) |
| Authentication | [Bearer token or headers from environment variables](#authentication) |

Cross-machine cache reuse is verified against bazel-remote and NativeLink.
Remote execution of commands, annotated scripts, and build graph actions is
verified against NativeLink. Hosted services such as BuildBuddy and EngFlow are
unverified.

## Prerequisites

- A gRPC endpoint for a REAPI v2 service that supports SHA-256 digests.
- Permission for clients to write to the action cache. Struo publishes its
  results through `UpdateActionResult`, which some services allow only for
  specific instance names or credentials.
- For execution, workers whose platform provides the tools your actions run,
  and a POSIX `/bin/sh` for actions that set a working directory or redirect
  output.

## Configuration

Name the service in the repository root `struo.toml` and bind it to caching,
execution, or both:

```toml
[infrastructures.bazel]
kind = "reapi"
url = "grpcs://remote.example.com"
instance_name = "main"
platform = { OSFamily = "linux", container-image = "docker://ubuntu@sha256:..." }

[infrastructure.cache]
provider = "bazel"

[infrastructure.execution]
provider = "bazel"
```

| Field | Meaning |
| --- | --- |
| `url` | gRPC endpoint. `grpcs://` uses TLS with the system's root certificates; `grpc://` connects without TLS. |
| `instance_name` | REAPI instance name the service partitions entries by. Empty by default. |
| `token_env` | Name of an environment variable holding a token sent as `authorization: Bearer <token>`. |
| `headers_env` | gRPC headers mapped to the environment variables holding their values. |
| `platform` | Platform properties each remote action requests. They are part of the action's cache key. |
| `execution_root` | Absolute directory the service runs each action in, for services that use a fixed one. |
| `max_concurrency` | Remote actions submitted at once. Defaults to 64. |

Remote execution reads inputs from the service's CAS, so bind
`infrastructure.cache` and `infrastructure.execution` to the same
infrastructure.

### Authentication

The credential fields name environment variables, never their values, so
tokens stay out of configuration files. A named variable that is unset or
empty fails the command instead of sending an anonymous request.

```toml
[infrastructures.bazel]
kind = "reapi"
url = "grpcs://remote.example.com"
headers_env = { "x-api-key" = "REMOTE_API_KEY" }
```

Tokens are read when the command starts. A token that expires during a long
command turns later requests into refusals.

## Usage

Run cacheable scripts and builds as usual for the shared cache. Add `--remote`
to run uncached actions on the service:

```sh
struo build --remote your_target
struo exec --remote -- uname -m
```

Annotated scripts select the service with `# struo remote "bazel"`. See
[Remote Execution](/guide/infrastructure/remote-execution) for declaring
inputs and outputs.

Verify sharing from a second machine with an empty local cache, the same
configuration and inputs. A hit on the first machine alone can come from its
local cache.

## Limits and cleanup

- Struo never deletes entries from the service; configure retention there. A
  result whose referenced content has been evicted is treated as a miss.
- Struo keys content by BLAKE3 and stores it under SHA-256 digests. Each
  published blob also gets a small action-cache entry that maps one digest to
  the other, so Bazel and Struo do not share entries.
- Without `execution_root`, Struo resolves execution-root paths relative to the
  action's input root. Actions that use such paths together with a working
  directory are refused; set `execution_root` when the service runs actions in
  a fixed directory.
- The service may run an action more than once, so only duplicate-safe actions
  should run remotely.
- Struo does not support client certificates or custom certificate
  authorities yet.

## Next steps

- [Remote Execution](/guide/infrastructure/remote-execution): declare the
  inputs and outputs remote actions need.
- [Cache provider contract](/reference/infrastructure/cache#existing-reapi-transport):
  see the REAPI calls and digest mappings Struo uses.
