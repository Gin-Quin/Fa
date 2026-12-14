---
status: todo
priority: P1
milestone: alpha
area: Runtime
tags: [runtime, comptime, collections, types, unions]
---

# Distinguish Pool and Columnar at compile time

Both kinds use `Value::Pool`. In [the same program as the JavaScript case](../reviews/repros/comptime-is-kinds/pool-and-columnar.fa), the static row at `1a904fba1` answers true to all four tests in both calls on both engines, even with different element types. It must match native runtime evaluation, `true false true false / false true false true`.

Carry the distinction through compile-time lowering, construction, copies, filtering and type tests. Preserve the array kind of ordered columnars. [JavaScript runtime identity](Distinguish%20Pool%20and%20Columnar%20in%20type%20tests.md) is a separate observable failure.
