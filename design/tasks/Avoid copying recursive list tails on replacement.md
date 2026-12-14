---
status: backlog
priority: Non classée
area: Ownership
tags:
  - native
  - javascript
  - ownership
  - recursion
---

# Avoid copying recursive list tails on replacement

**Walking a recursive list by replacement copies the rest.** `cursor = cursor.tail` (`js-list-prepend.fa`'s walk) copies the remaining chain at each step: 20,000 / 40,000 / 80,000 nodes take 1.0 / 4.9 / 24.3 s natively (O3), while building the list by `list = List { head, tail = list }` is linear. A read of a field of the replaced binding is a move of that field (path liveness, after M12).

**Shared recursive move proof.**
JS now consumes a single replaced optional root without calls, repeated reads, closures, suspension or resources. Move the proof into shared analysis and detach native selected children before destruction with alias/arena safety. Native prepend already moves; cursor = cursor.tail remains quadratic (20k: 2.77 s; 200k: 329.43 s). See "Waiting-branch integration" and the integration report.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
