---
status: backlog
priority: Non classée
milestone: beta
area: Native
tags:
  - native
  - unions
  - codegen
  - javascript
  - collections
  - interpreter
ids:
- '17'
---

# Select union members for native compile-time constants

Choose the union member that matches the actual compile-time value before boxing it. Cover both collections used as union members and unions used as collection keys.

**Static union-key tables natively.**
A `static` `Set` or `Map` with `Float | String` keys passes `fa check` but native and wasm refuse it at `fa build` ("this compile-time value is not supported by the native backend yet"), at O0 and O3; Bun prints the expected result. [static-union-minimal.fa](../reviews/repros/union-float-keys/static-union-minimal.fa) isolates it (a Float-only list in the union-typed set works, a String-only one fails); [constant-tables.fa](../reviews/repros/union-float-keys/constant-tables.fa) prints `3 true true 3 2 4` twice then `2 true true 2 2 4` on Bun. Cause found by the reviewer: `lower/constants.rs` picks the first union member whose `value_has_type` accepts the constant, and its fallback accepts mismatched scalar types, so a String constant can select the Float member; resolve the primitive member from the constant's actual type before boxing. The read-only table builder (`lower/tables.rs`, scalar keys only) would also need a compile-time hash and deduplication rule for union keys to store them read-only.

**Natively, a union holding a collection computed at compile time is not built.** `let fixed = @first()` with `first(): Array<Integer> | Set<Integer>`: native, wasm and native-freestanding refuse "this compile-time value" (`lower/constants.rs`). Fixture: `packages/cli/tests/programs/list-literal-union.fa` line 5 (in the three LLVM skip lists).
