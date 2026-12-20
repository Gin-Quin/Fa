---
status: backlog
priority: P2
milestone: beta
area: Compiler
tags: [compiler, interpreter, javascript, native]
---

# Stop when memory runs out on every engine

The [documentation](../../documentation/values/errors.md) says that a program that runs out of memory stops, with the status 101. No engine does it: the interpreter aborts on a failed allocation, and Bun ends with its own error.

A program of level 0 can already reach it by doubling a string in a loop. Decide the text of the stop and how each engine detects the failure, then add the program to the conformance of its level.

On 2026-12-20 a generated program did exactly that (`u += u` 27 times in three nested loops, then `console.log(u)`): the interpreter asked for tens of gigabytes and the kernel killed the session of the lead, twice. Until an engine stops by itself, a generated program runs alone in a process under `ulimit -v`. The priority moved from `P3` to `P2` for that reason.
