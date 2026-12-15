---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, generics, optionals, checks, ownership]
---

# Keep possible absence when assigning a generic value

[Assign a value of type `P` to a mutable `P?` slot](../reviews/repros/alpha-projections/generic-assign-optional.fa). At `c6a826c10` the checker marks the return of 7 unreachable. Bun, Node and native O0 and O3 all execute it for `probe<Integer?>(none)`. The program must print 7 then 42. A [generic optional](../../documentation/values/optionals.md) can remain absent after the assignment. A type argument can already include `None`.

Replace the test and final result with `when slot is { none => 7 … else => 42 }` using one arm per line. Both package paths currently reject `none` with `E-WHEN-3`. Preserve the same feasible branches for initialization and assignment, both test polarities, a parameter with an optional bound and a forwarded parameter. A guard excluding absence must keep that fact until the place is changed. Preserve concrete and nonoptional bounds, unrelated diagnostics and copy checks on live branches.
