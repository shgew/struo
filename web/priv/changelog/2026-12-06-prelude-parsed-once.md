---
title: Faster first start on an empty cache
date: 2026-12-06
---

The first command on a machine reads the target kind schemas and native
project declarations out of the built-in modules, then stores them for later
runs. That evaluation parsed every built-in file twice: once only to learn
which functions it defines, so files can refer to functions in later files,
and once to evaluate it.

Struo now records each built-in file's function names when it is built and
parses each file once. It also continues as soon as the declarations are
read, without waiting for the evaluated modules to be released. On an empty
cache the evaluation went from about 250 to about 190 milliseconds and uses
40 milliseconds less processor time, which matters most for fresh continuous
integration machines. Later runs read the stored schemas as before, and
workspace modules are unaffected.
