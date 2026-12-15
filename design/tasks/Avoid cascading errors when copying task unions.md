---
status: backlog
priority: Non classée
milestone: release
area: Calls
tags:
  - ownership
  - concurrency
  - unions
  - calls
---

# Avoid cascading errors when copying task unions

**`copy` of a local union holding a task also reports a wrong `MEM002`.** `let held: Task<Integer> | Integer = start compute(6)`, `let other = copy held`: `MEM003` as it should, plus `MEM002` "`copy held` reaches `held` through a conditional or an optional chain", though `held` is a plain local. `design/reviews/repros/native-union-task/copy-union.fa`.

In [a projection of a rejected copy](../reviews/repros/alpha-workers/ownership/copied-parent-task.fa), `(copy box).part` copies the whole box. On `d1aaa78e5` it gets `MEM003` and an erroneous `MEM002` claiming an optional or conditional chain. Only the copy error should remain. Check independent uses of the same owner too. Keep this distinct from `copy box.part`, where the field itself is copied.
