---
status: backlog
priority: Non classée
area: Iteration
tags:
  - codegen
  - collections
  - iteration
ids:
- E6
- '23'
---

# Unify iteration lowering across engines

Represent iteration kinds with one form in `lower/iteration.rs`. Adopt it first at compile time for [Bytes writes](Preserve%20compile-time%20writes%20through%20Bytes%20iteration.md), then on JavaScript and LLVM.

[Other work by area](../todo.md#Other%20work%20by%20area)
