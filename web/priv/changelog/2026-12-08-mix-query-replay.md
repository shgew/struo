---
title: Read-only queries reuse settled Mix graphs
date: 2026-12-08
---

Mix projects resolve their dependencies by running Mix itself, confined to a
read-only view of the workspace with network access denied. Those metadata
commands are never cached, so until now a settled Mix graph could not answer
`struo query` or affected-test selection: a read-only query does not run
commands, and nothing recorded what the commands had read.

On Linux, Struo now traces these commands and records every path they read,
probed, listed or executed, including paths they looked for and did not find.
A query checks each of those paths again instead of running Mix, and asks for
a build when any of them changed. Elixir toolchain probes are keyed by the
Elixir and Erlang installations and the inherited environment the same way.
Building one Mix environment at a time, such as `mix-dev-resolved` and then
`mix-prod-resolved`, now adds to one stored graph, which queries reuse once
every environment is settled.

Target kinds can ask for the same record with `run_action(track_reads = True)`
on read-only workspace commands. Other hosts run these commands as before and
do not replay them.
