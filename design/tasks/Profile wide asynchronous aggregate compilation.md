---
status: backlog
priority: Non classée
area: Performance
tags:
  - codegen
  - concurrency
  - performance
---

# Profile wide asynchronous aggregate compilation

**Wide asynchronous aggregate compilation.** Profile optimized compilation of
`packages/cli/tests/programs/inline-array-second-wide-async.fa`. Its native and
freestanding executions and leak checks pass within the 512 MiB compiler
budget, but optimized compilation is still expensive. Preserve the memory ABI,
snapshot evaluation order and all result/callback/key assertions while reducing
scalar expansion; use a controlled CPU-5 measurement before claiming a gain.

[4. Performance](../todo.md#4.%20Performance)
