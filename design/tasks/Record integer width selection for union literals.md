---
status: backlog
priority: Non classée
area: Unions
tags:
  - types
  - unions
---

# Record integer width selection for union literals

**Store integer literals in a union with two integer widths.** Native and wasm reject both a binding and an argument after checking succeeds. Record the selected member in the analyzer. Bun prints `true false` and `int32 8` in `design/reviews/repros/cleanup-2026-12-11d/literal-int32-int64.fa` and `design/reviews/repros/cleanup-2026-12-11d/literal-argument-int32-int64.fa`.

[Unions and patterns](../todo.md#Unions%20and%20patterns)
