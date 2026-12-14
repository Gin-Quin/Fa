---
status: backlog
priority: Non classée
area: Effects
tags:
  - types
  - unions
  - checks
  - effects
---

# Resolve effect paths through union member fields

**An effect path through a field of a parameter typed by a union member is `EFF008` (pre-existing; found by the reviewer of `narrowed-optional-reference`, 2026-12-09).**
`function grow = (item: Shape.Circle) mutates item.radius => { item.radius += 1 }`: "`item` has no field `radius`". The path lookup of the effects doesn't read a member's payload (what `field_type` of `check/references.rs` does for places). A false refusal. Program: `design/reviews/repros/narrowed-optional-reference/review-5/m01-member-field-effect.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
