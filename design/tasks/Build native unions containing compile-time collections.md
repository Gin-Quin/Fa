---
status: backlog
priority: Non classée
area: Unions
tags:
  - native
  - collections
  - interpreter
  - unions
---

# Build native unions containing compile-time collections

**Natively, a union holding a collection computed at compile time is not built.** `let fixed = @first()` with `first(): Array<Integer> | Set<Integer>`: native, wasm and native-freestanding refuse "this compile-time value" (`lower/constants.rs`; see also "Static union-key tables natively"). Fixture: `packages/cli/tests/programs/list-literal-union.fa` line 5 (in the three LLVM skip lists).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
