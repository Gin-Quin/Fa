---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - references
  - checks
  - ownership
  - reactivity
---

# Track external references in derived values

**A `derived` value reading a reference made outside it stays stale (for the owner; found by reactive-refusals, 2026-12-10).**
`use head = names[0]` then `derived both = "{head} {tick}"` in the entry function, `names = ["replaced…"]`, `tick = 1`: Bun prints the first string twice, as a `watch` block did before Q3 refused it (`REF023`, `watch_reads_outer_reference`). Refusing it the same way (one more `ReactiveBody` in that predicate, the message already has a `derived` form) is the likely answer; the owner decided Q3 for `watch` only. Program: `design/reviews/repros/reactive-refusals/derived-outer-reference.fa`.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
