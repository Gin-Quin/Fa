---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - native
  - ownership
---

# Drop temporary spread resources on Bun

**Bun never destroys a resource written in place as a spread's source.**
`let empty = { ...Handle { descriptor = 9 } }` prints `closed 9` natively and nothing on Bun: the temporary is not dropped by the JavaScript generator after its fields are spread (a named local is). Same family: the fresh resources of a `for` pattern's absent-field default are never destroyed on Bun (`design/reviews/repros/review-round-2/loop-fresh-default/`, refused since a3ebc577: `MEM003`, a default that always makes the value), and natively a loop pattern's optional default is not selected (`design/reviews/repros/review-round-2/loop-optional-default/`: native prints `0 0 7`, Bun `7 7 7`; refused since a3ebc577: `MEM003`, a default makes a copy).

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)
