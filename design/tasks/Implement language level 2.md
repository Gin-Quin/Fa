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

Extend the [standalone test runner](Run%20test%20blocks%20with%20fa%20test.md) with package and workspace discovery, configuration, neighbouring modules and helpers in namespaces.

Move a predicate across a file boundary and check that its caller still proves the same precondition. Exercise function contracts through a stored function.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
