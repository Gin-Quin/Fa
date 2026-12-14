---
status: backlog
priority: Non classée
area: Closures
tags:
  - patterns
  - types
  - checks
  - closures
---

# Preserve pattern captures in returned closures

**A closure returned as a `when` arm's value loses its pattern capture (pre-existing; found by the review of `mem004-record-fields`, 2026-12-06).**
`when holder is { Box as { name } => () => name }` returned from a function, `name` a `String` field binding of a local (also a `String` or record union payload, and a field pattern of an `Array` element, where `owner_place` already finds the owner): `fa check` accepts, Bun prints, native refuses (`a function reading a local of the function around it (a closure) is not supported by the native backend yet`). Expected `MEM004` at the escaping closure, as when the arm stores the lambda (`readers.push`). Programs: `design/reviews/repros/mem004-record-fields/review-1/when-field.fa`, `design/reviews/repros/mem004-record-fields/review-1/when-string.fa`, `design/reviews/repros/mem004-record-fields/review-1/when-union.fa`, `design/reviews/repros/mem004-record-fields/review-1/when-collection-control.fa`. Fix: keep each arm result's closure captures and reference origins through the join (`check/patterns.rs`).

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
