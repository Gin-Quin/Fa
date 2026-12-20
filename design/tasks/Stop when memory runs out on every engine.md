---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [compiler, interpreter, javascript, native]
---

# Stop when memory runs out on every engine

The [documentation](../../documentation/values/errors.md) says that a program that runs out of memory stops, with the status 101. No engine does it: the interpreter aborts on a failed allocation, and Bun ends with its own error.

A program of level 0 can already reach it by doubling a string in a loop. Decide the text of the stop and how each engine detects the failure, then add the program to the conformance of its level.
