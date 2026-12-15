---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Select generic union members on JavaScript]]"]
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

Paused for [generic selection](Select%20generic%20union%20members%20on%20JavaScript.md). Dispatch once, even when the selected member needs no cleanup. A second untyped traversal can reach a channel’s shared buffer. Check local state, replacement, wrapped and inline named payloads, and projection order for retained and omitted fields.

**On JavaScript, a union of a type parameter and a resource is never dropped.**
`held: Item | Resource` in a generic type, dropped in a generic function: nothing is destroyed and a task given as `Item` runs (Bun: `made resource`, `made resource`, `computed 3`); natively each value is dropped as itself (`drop 2`, `other 1`, `drop 2`). `member_test` (`generate/resources.rs`) has no run-time test telling a type parameter apart from an object member, so the union gets no drop; narrowing has the same gap (`if held is Resource` is `typeof … === "object"`, true for an object `Item`: `type_test`, `generate/when.rs`), and the analyzer doesn't refuse the union (TY040 is for concrete members). `design/reviews/repros/js-task-beside-resource/generic-member.foreign.fa`.
The same missing test affects `Item | Integer`. In `design/reviews/repros/safety5-settled/union.foreign.fa`, Bun omits `drop 1` between `held false` and `done`.

The same missing dispatch affects [an unconstrained parameter beside a task](../reviews/repros/alpha-drops/generic.fa). On `1a904fba1` the untyped task walk happens to stop the child, printing `waiting false`. With only the existing typed cleanup the child is still waiting. Preserve the former result without looking inside unrelated objects or shared handles.

[Ordinary fields](../reviews/repros/alpha-drops/owner-fields.foreign.fa) also require 5, 7, 9, 3 after `end`. At `70d392588`, varying the declaration over its six permutations leaves Bun and Node printing 5, 3, 7, 9 each time. With [completed tasks](../reviews/repros/alpha-drops/fields.foreign.fa) both print in declaration order instead of reverse declaration order. Preserve the forward traversal of the array and cover cancellation as well as return. See the [native case](Drop%20native%20record%20fields%20in%20reverse%20declaration%20order.md).
