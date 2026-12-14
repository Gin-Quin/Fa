---
status: backlog
priority: Non classée
area: Native
tags:
  - native
  - unions
  - codegen
  - javascript
ids:
- '17'
---

# Lower static union key tables on native

**Static union-key tables natively.**
A `static` `Set` or `Map` with `Float | String` keys passes `fa check` but native and wasm refuse it at `fa build` ("this compile-time value is not supported by the native backend yet"), at O0 and O3; Bun prints the expected result. [static-union-minimal.fa](../reviews/repros/union-float-keys/static-union-minimal.fa) isolates it (a Float-only list in the union-typed set works, a String-only one fails); [constant-tables.fa](../reviews/repros/union-float-keys/constant-tables.fa) prints `3 true true 3 2 4` twice then `2 true true 2 2 4` on Bun. Cause found by the reviewer: `lower/constants.rs` picks the first union member whose `value_has_type` accepts the constant, and its fallback accepts mismatched scalar types, so a String constant can select the Float member; resolve the primitive member from the constant's actual type before boxing. The read-only table builder (`lower/tables.rs`, scalar keys only) would also need a compile-time hash and deduplication rule for union keys to store them read-only.

[3. Completeness](../todo.md#3.%20Completeness)
