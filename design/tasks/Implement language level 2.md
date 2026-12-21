---
status: backlog
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, levels, level-2, modules, generics, functions]
ids: []
depends-on: ["[[Implement language level 1]]"]
---

# Implement language level 2

Add [multi-file modules](../../documentation/architecture/modules.md), generics, user-defined methods, destructuring, maps, sets and function values.

## When the level opens

Move a predicate across a file boundary and check that its caller still proves the same precondition. Exercise function contracts through a stored function.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
