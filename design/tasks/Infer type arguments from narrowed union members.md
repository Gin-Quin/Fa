---
status: backlog
priority: Non classée
area: Effects
tags:
  - types
  - patterns
  - checks
  - effects
---

# Infer type arguments from narrowed union members

**The narrowing to a union member doesn't infer a type parameter (pre-existing; found by the reviewer of `narrowed-optional-reference`, 2026-12-09).**
Inside `if holder.shape is Shape.Circle`, `clearTags(holder.shape)` with `<Item: Tagged>(item: Item)` is `GN010` (`Shape` doesn't satisfy `Tagged`), while the narrowing of an optional to its payload is used. A false refusal. Program: `design/reviews/repros/narrowed-optional-reference/review-4/h01-union-member-argument.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
