---
status: backlog
priority: Non classée
area: Tasks
tags:
  - ownership
  - calls
  - types
  - tasks
---

# Release sibling resources of temporary call arguments

**A resource field read out of a temporary for a call leaves its sibling alive longer on JavaScript.**
`consume(hold(1).resource)` borrows the field. Bun prints `consume 1`, `drop 1`, `drop 2`. Native prints `drop 2`, `consume 1`, `drop 1`. Both destroy the selected field after the call. See `design/reviews/repros/js-detached-leftovers/field-of-temporary.foreign.fa`.
Nested fields also differ in sibling drop order. For `outer(4).pair.left` Bun destroys 5 then 6 while native destroys 6 then 5. See `design/reviews/repros/alpha-js/nested-fields.foreign.fa`. The same difference occurs for `chain(60).next?.item.value` in `design/reviews/repros/native-moves-leftovers/review-1/edges.foreign.fa`. Native drops 60 before printing the field and JavaScript drops 61 then 60 after printing it.

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)
