---
title: Vendored JavaScript package managers run from the staged tree
date: 2026-11-28
---

React Native dependency installs and JavaScript builds now stage explicit
workspace-relative package manager executables, such as a checked-in Yarn
release. The checkout path no longer changes the action key for the launcher.
