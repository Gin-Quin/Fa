---
status: backlog
priority: Non classée
area: Unions
tags:
  - javascript
  - collections
  - unions
---

# Print tuples inside unions on Bun

**On Bun, a tuple printed through a union prints as an array.** `let held: (Integer, String) | String = (1, "a")`: Bun `[1, "a"]`, native `(1, "a")`, as the tuple alone prints on both (`design/reviews/repros/architect-union-boxing/n2.fa`, `h-scalars.fa`).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
