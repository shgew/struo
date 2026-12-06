---
title: Resolve locked Cargo workspaces in one registry round
date: 2026-12-06
---

The first build of a Cargo workspace with empty caches spent several seconds
resolving dependencies before it compiled anything. Struo read the registry
index one dependency level at a time, and decoded every published release of
every package it met.

When a `Cargo.lock` exists, Struo now asks for the index of every package the
lockfile names in the first round, and reads only the versions the lockfile
pins. On a workspace with about 300 locked packages this replaces five rounds
with one and removes about four seconds from a build that starts with empty
caches.

A lockfile that no longer satisfies the manifests resolves as before. When the
pinned versions do not give a selection without backtracking, Struo reads the
complete index of every package it observed and resolves again. Building a
`cargo_lockfile` proposal always reads the complete index.

Opening a workspace also does less repeated work. One command checks each
loaded file, directory listing and discovered project once, where it used to
check them again for every record it validated, and native project discovery
lists each directory once per scan.
