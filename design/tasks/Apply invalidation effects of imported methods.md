---
status: backlog
priority: Non classée
area: Effects
tags:
  - references
  - calls
  - types
  - effects
---

# Apply invalidation effects of imported methods

**Another file's method called through its type's name or as a value invalidates nothing.**
`Box.set(box, …)` is `REF001` in one file, nothing in two; `let setter = box.set` then `setter(…)` invalidates nothing in one file or two (see also [method value effects](Remap%20receiver%20effects%20for%20method%20values.md)). Bun `AN001`, native refuses. Programs: `design/reviews/repros/effects-callee-mapping/review-1/a03-one-file.fa`, `design/reviews/repros/effects-callee-mapping/review-1/a03-type-name-call/`, `design/reviews/repros/effects-callee-mapping/review-1/a04-method-value-one-file.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
