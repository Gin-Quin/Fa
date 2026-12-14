---
status: backlog
priority: Non classée
area: Ownership
tags:
  - types
  - concurrency
  - ownership
---

# Track boolean facts and literal subjects in flow

**No Boolean facts nor literal subjects in the flow (E3h review M2, 2026-11-25).**
A store skips a result the checker found unreachable (`UNREACHABLE`, set by `check` on every node), but the checker doesn't know that `when false is { true => tasks … }`, `when 0 is { 1 => tasks … }` or `if flag { when flag is { false => tasks … } }` (nor `if flag { if flag { … } else { tasks } }`) can't take that arm, so those stores take `tasks` (`MEM002` on a later read; main accepted them since nothing was taken): `reviews/repros/store-consumes-branch-results/deadwhen{,-flag-expr}.fa`. Integer facts work (`async-dead-branch-result.fa`). Needs narrowing by Boolean value and by a constant subject.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
