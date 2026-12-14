---
status: backlog
priority: Non classée
area: Unions
tags:
  - checks
  - javascript
  - ownership
  - unions
---

# Check Void breaks in value loops

**A `break` whose value is `Void` is accepted in a `loop` used as a value.**
`check_loop` drops every `Void` entry of `break_types` before `branches_type`, the value-less `break`s (`E-LOOP-11`) and a `break console.log("x")` alike, so `E-IF-3` never fires: Bun prints `undefined`, native refuses "a value of type `Void`" (`design/reviews/repros/conditional-typed-by-its-sides/loop-void-break.fa`). Fix: drop only the value-less `break`s (their entry holds the `break` node itself since conditional-typed-by-its-sides).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
