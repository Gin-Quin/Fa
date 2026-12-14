---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - runtime
  - reactivity
---

# Track reactive getOrInsert reads

**A `getOrInsert` result read in a `watch` block or a `derived` value is not tracked.**
`watch { console.log("value {counts.getOrInsert("k", 0)}") }`, then `counts["k"] = 3` and a wait: Bun and native print `value 0` only (expected `value 3` too). `builtin_writes` returns a written chain, and the receiver is read (tracked on the callee) only when nothing is written (`check/reactivity.rs`, "a read of the receiver as a whole"). Program: `design/reviews/repros/created-element-notifies/review-1/getorinsert-watch.fa`.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
