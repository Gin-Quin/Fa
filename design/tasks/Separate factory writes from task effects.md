---
status: backlog
priority: Non classée
area: Effects
tags:
  - concurrency
  - checks
  - ownership
  - effects
---

# Separate factory writes from task effects

**A factory's own synchronous write of a module value counts as its task's (false refusal, sound; task-borrows-module-effects, 2026-12-09).**
The task of a call's result changes every module value the call's effects change, the callee's own writes included: a factory writing `total` before it returns a task over nothing refuses a read of `total` while the task is pending. An exact published fact if a fixture needs it. At the top level, a callee's effect on a parameter writes a top-level local (`is_module_level`), which counts too. Pre-existing, with a direct `start` too: a read of a module value through a call (`read()` returning `total`) or from another file (`library.counting.total`) while a task modifies it is accepted (`design/reviews/repros/task-borrows-module-effects/sameread.fa`, `design/reviews/repros/task-borrows-module-effects/pkg/`). Also: a write of a module value a pending task modifies is reported twice (`total += 1`, `total = 5`: once at the name, once at the assignment; base too). The same over-approximation for a task a callee keeps in a module value (task-borrows-kept): the call's own write of `kept` counts as the kept task's, so `spawnKept()` twice, or a read of `kept` after it, is `REF013` (`design/reviews/repros/task-borrows-kept/twice.fa`), and so is such a call in a loop from its second round, a callee that only replaces the kept value (`kept = []`) called twice, and at the top level a method `mutates self` of a top-level value that may hold a task called twice (`design/reviews/repros/task-borrows-kept/review-1/c1-callees.fa` line 80, `design/reviews/repros/task-borrows-kept/review-1/c2-callees.fa` lines 74–75, `design/reviews/repros/task-borrows-kept/review-1/f1-top-level-parameters.fa` lines 19–21; the writes don't say whether a parameter's or the callee's own effect made them). A callee keeping a task through a callback given to a built-in (`[1, 2].map((_item) => spawnKept())`) leaves no task pending (`design/reviews/repros/task-borrows-kept/review-1/d1-callbacks.fa` line 26: only declared functions and function values are asked, so that `kept.push(start increment())` stays the direct form). A store's hint "declare what it uses where the task is stored" can't be followed through a guard or a channel; a guard storing into a mutex local of the function is judged as storing outside it (`task-every-holder-errors.fa` lines 161 and 171), since the mutex's copies aren't followed.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
