---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags:
  - javascript
  - unions
  - generics
  - tasks
  - ownership
---

# Drop generic union members on JavaScript

**On JavaScript, a union of a type parameter and a resource is never dropped.**
`held: Item | Resource` in a generic type, dropped in a generic function: nothing is destroyed and a task given as `Item` runs (Bun: `made resource`, `made resource`, `computed 3`); natively each value is dropped as itself (`drop 2`, `other 1`, `drop 2`). `member_test` (`generate/resources.rs`) has no run-time test telling a type parameter apart from an object member, so the union gets no drop; narrowing has the same gap (`if held is Resource` is `typeof … === "object"`, true for an object `Item`: `type_test`, `generate/when.rs`), and the analyzer doesn't refuse the union (TY040 is for concrete members). `design/reviews/repros/js-task-beside-resource/generic-member.foreign.fa`.
The same missing test affects `Item | Integer`. In `design/reviews/repros/safety5-settled/union.foreign.fa`, Bun omits `drop 1` between `held false` and `done`.

The same missing dispatch affects [an unconstrained parameter beside a task](../reviews/repros/alpha-drops/generic.fa). On `1a904fba1` the untyped task walk happens to stop the child, printing `waiting false`. With only the existing typed cleanup the child is still waiting. Preserve the former result without looking inside unrelated objects or shared handles.
