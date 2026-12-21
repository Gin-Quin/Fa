---
status: todo
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, levels, level-2, modules, generics, functions]
ids: []
depends-on: ["[[Implement language level 1]]"]
---

# Implement language level 2

Add [multi-file modules](../../documentation/architecture/modules.md), generics, user-defined methods, destructuring, maps, sets and function values.

## Where to start

Start with two files and a predicate. Export the predicate from one file, import it from the other and prove the same [precondition](../contracts.md) as in a single file. Test a missing export and a cyclic dependency as separate cases. Keep [level 1](Implement%20language%20level%201.md) programs running unchanged.

## Acceptance

- Resolve declarations across files and check access to module values in initialization order. Extend the [standalone test runner](Run%20test%20blocks%20with%20fa%20test.md) with package and workspace discovery, configuration, neighbouring modules and helpers in namespaces.
- Check generic declarations, user methods and destructuring. Exercise a contract through a stored function and a callback on an array.
- Exercise membership in [maps](../../documentation/collections/maps.md) and [sets](../../documentation/collections/sets.md), including repeated keys.
- Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them. Compare the interpreter and both JavaScript outputs.
