---
status: backlog
priority: Non classée
area: Native
tags:
  - native
  - types
---

# Preserve native rest object field order

**Rest objects print in name order natively.**
`for { name, ...rest } in people` with `Person = { name, zeta, alpha }` prints `{ alpha = 0, zeta = 0 }` on LLVM targets and `{ zeta = 0, alpha = 0 }` on Bun and at compile time ([program](../reviews/repros/native-completeness/rest-order-loop.fa); object order already differs between targets on trunk: [control](../reviews/repros/native-completeness/anon-order.fa)). Part of [O34c](Complete%20static%20type%20field%20enumeration.md): the rest type is a structural type, whose order is its static type's.

[3. Completeness](../todo.md#3.%20Completeness)
