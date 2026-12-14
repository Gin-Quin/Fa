---
status: backlog
priority: Non classée
area: Effects
tags:
  - codegen
  - references
  - collections
  - effects
---

# Compile aliases of collection lengths

**An alias of a `.length` passes `fa check` but no backend compiles it (pre-existing on `98cadb5f`; found by the reviewer of `narrowed-optional-reference`, 2026-12-09).**
`use length = middle.items.length`, `middle.items.push(…)`, `console.log(length)`: accepted; Bun throws `ReferenceError: length is not defined`, native says "this place is not supported by the native backend yet". Lower the alias of a length as a read of the collection's length, or refuse it in `fa check`. The same below an optional narrowed by a test is a false `REF001` ("A direct write below an optional narrowed by a test…"). Programs: `design/reviews/repros/narrowed-optional-reference/review-5/j01-length-alias-twin.fa`, `design/reviews/repros/narrowed-optional-reference/review-5/j02-length-alias-narrowed.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
