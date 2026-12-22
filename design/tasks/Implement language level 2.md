---
status: blocked
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, levels, level-2, modules, generics, functions]
ids: []
depends-on:
  - "[[Implement language level 1]]"
  - "[[Resolve declarations across Fa files]]"
  - "[[Initialize module values in dependency order]]"
  - "[[Resolve namespace members and aliases]]"
  - "[[Run packages, scripts and tests]]"
  - "[[Check generic declarations and applications]]"
  - "[[Call methods defined by the user]]"
  - "[[Destructure values and patterns]]"
  - "[[Store and call functions and closures]]"
  - "[[Compose and partially apply functions]]"
  - "[[Call functions from collection operations]]"
  - "[[Implement maps and sets]]"
  - "[[Review level 2 diagnostics and implementation notes]]"
---

# Implement language level 2

Add [multi-file modules](../../documentation/architecture/modules.md), generics, user-defined methods, destructuring, maps, sets and function values.

## Work by area

- [Resolve declarations across Fa files](Resolve%20declarations%20across%20Fa%20files.md)
- [Initialize module values in dependency order](Initialize%20module%20values%20in%20dependency%20order.md)
- [Resolve namespace members and aliases](Resolve%20namespace%20members%20and%20aliases.md)
- [Run packages, scripts and tests](Run%20packages%2C%20scripts%20and%20tests.md)
- [Check generic declarations and applications](Check%20generic%20declarations%20and%20applications.md)
- [Call methods defined by the user](Call%20methods%20defined%20by%20the%20user.md)
- [Destructure values and patterns](Destructure%20values%20and%20patterns.md)
- [Store and call functions and closures](Store%20and%20call%20functions%20and%20closures.md)
- [Compose and partially apply functions](Compose%20and%20partially%20apply%20functions.md)
- [Call functions from collection operations](Call%20functions%20from%20collection%20operations.md)
- [Implement maps and sets](Implement%20maps%20and%20sets.md)
- [Review level 2 diagnostics and implementation notes](Review%20level%202%20diagnostics%20and%20implementation%20notes.md)

Use `just tasks list --tag level-2 --status todo` for the ready tasks. The [journal](../journal.md#2026-12-22) records the integrated changes.

## Acceptance

- Resolve declarations across files and check access to module values in initialization order. Extend the [standalone test runner](Run%20test%20blocks%20with%20fa%20test.md) with package and workspace discovery, configuration, neighbouring modules and helpers in namespaces.
- Check generic declarations, user methods and destructuring. Exercise a contract through a stored function and a callback on an array.
- Exercise membership in [maps](../../documentation/collections/maps.md) and [sets](../../documentation/collections/sets.md), including repeated keys.
- Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them. Compare the interpreter and both JavaScript outputs.
