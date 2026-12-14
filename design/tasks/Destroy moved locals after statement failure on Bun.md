---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - ownership
---

# Destroy moved locals after statement failure on Bun

**Bun never destroys a local moved by a statement that then fails.** `return (given, try fail(number))` with `fail` throwing: native destroys `given` once on the error path, Bun never (a leak); the same for a local that is not optional. Program: `design/reviews/repros/native-narrowed-move/review-1/failed-statement-twin.foreign.fa`.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)
