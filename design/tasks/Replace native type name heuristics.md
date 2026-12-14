---
status: backlog
priority: Non classée
area: Generics
tags:
  - native
  - types
  - generics
ids:
- WP10
---

# Replace native type name heuristics

**The `$` detour of the native type facts.** `codegen-llvm/src/facts.rs` (the `name.contains('$')` test) treats a type name containing `$` as generic because "nominal union arguments are spelled even when their flags describe only the union's runtime value": since T2 a named union holding a parameter has `HAS_PARAM`, so the detour may leave (needs an LLVM run).

[Generic follow-ups](../todo.md#Generic%20follow-ups)
