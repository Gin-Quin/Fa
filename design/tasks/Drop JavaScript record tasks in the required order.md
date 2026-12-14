---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags:
  - javascript
  - concurrency
  - ownership
  - tasks
---

# Drop JavaScript record tasks in the required order

**JavaScript drops tasks inside an object in property order.**
In `design/reviews/repros/safety4-before/whole.foreign.fa`, a consumed object holds two completed tasks. Bun prints `drop 3` then `drop 5` on both cancellation and return, native the reverse. `faDropTasks` traverses `Object.values` in insertion order. Use the declared field order for destruction, including when a task owns the whole object before its first turn.

Use the type and the active payload to identify the owned children and their order. A search through JavaScript object properties misses the declaration order and can cross into shared storage. On return, cancellation before the first turn and ordinary scope exit, drop only what is still owned.

In the [named union](../reviews/repros/alpha-collection/named.fa), its [member](../reviews/repros/alpha-collection/member.fa) and [an array of unions](../reviews/repros/alpha-collection/named-array.fa), Bun prints `waiting true` at `1a904fba1` after ordinary return. Native prints `waiting false`. Preserve the same correct result for the [recursive owner](../reviews/repros/alpha-collection/nested.fa) and [tuple](../reviews/repros/alpha-collection/named-tuple.fa), including a payload next to an empty task collection. Check deep values, moved fields, shared handles and out-of-order field names.

Paused on 2026-12-14 for [generic union dispatch](Drop%20generic%20union%20members%20on%20JavaScript.md). Replacing the untyped walk must retain the destruction of every previously handled task.
