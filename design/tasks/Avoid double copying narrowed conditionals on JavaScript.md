---
status: backlog
priority: Non classée
area: Unions
tags:
  - javascript
  - ownership
  - patterns
  - unions
---

# Avoid double copying narrowed conditionals on JavaScript

**On JavaScript, a lifted conditional stored as a narrower type is copied twice.**
`mutable a: Point = if flag { console.log("a"); w } else { w }` with `w: Wide` generates `a = copy$Point(w)` in each branch, then `a = copy$Point(a)` from `copy_assigned` on the conditional, which has no coercion of its own; the branches' narrowing copies are already fresh. Correct output, one copy too many (performance only).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
