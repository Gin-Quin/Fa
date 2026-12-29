---
status: backlog
priority: P3
milestone: next
area: Compiler
tags: [foreign, native, javascript]
ids: []
depends-on: ["[[Call C functions]]"]
---

# Pass C structures by value

A C function can take or give a structure by value, as `div` does. LLVM does not apply the rules of C for the registers, so the native engine classifies each structure for System V x86-64 and AAPCS64. `bun:ffi` has no structure: a shim compiled by its `cc` applies the rules of the platform. [The documentation](../../documentation/advanced/foreign-code.md) keeps how the previous compiler did it. Until then, a structure crosses the boundary behind a pointer.
