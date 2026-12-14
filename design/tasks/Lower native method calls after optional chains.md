---
status: backlog
priority: Non classée
area: Native
tags:
  - native
  - calls
  - types
  - codegen
---

# Lower native method calls after optional chains

**Native method calls after a longer optional chain.**
A method called after `?.` and more members is refused by the native backend, for an optional value as well as a reference: `maybe?.scores.push(2)` ("`push` on this value"), `maybe?.scores.indexOf(1)` ("this array method"), with `maybe: Team?`; Bun runs them. Also refused after `?.` alone: `row?.reverse()` ("this array method") and `row?.map(…)` (`Array#map`) on `row: Array<Integer>?`. The call lowering only takes the optional path when the callee itself is `?.member` (`lower/calls.rs`); `value?.a.b` for properties is continued by `objects.rs` (`View::OptionalAccess` target), calls should be the same. Related to "Whole-program native present continuations".

[3. Completeness](../todo.md#3.%20Completeness)
