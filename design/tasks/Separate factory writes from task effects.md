---
status: backlog
priority: Non classée
milestone: alpha
area: Effects
tags:
  - concurrency
  - checks
  - ownership
  - effects
  - calls
  - tasks
  - collections
  - references
---

# Separate factory writes from task effects

Attribute a pending task only the writes it can still make. Check both tasks returned by a factory and tasks stored in a module value, including stores made by another task.

**A factory's own synchronous write of a module value counts as its task's (false refusal, sound; task-borrows-module-effects, 2026-12-09).**
The task of a call's result changes every module value the call's effects change, the callee's own writes included: a factory writing `total` before it returns a task over nothing refuses a read of `total` while the task is pending. An exact published fact if a fixture needs it. At the top level, a callee's effect on a parameter writes a top-level local (`is_module_level`), which counts too.

Pre-existing, with a direct `start` too: a read of a module value through a call (`read()` returning `total`) or from another file (`library.counting.total`) while a task modifies it is accepted (`design/reviews/repros/task-borrows-module-effects/sameread.fa`, `design/reviews/repros/task-borrows-module-effects/pkg/`). Also: a write of a module value a pending task modifies is reported twice (`total += 1`, `total = 5`: once at the name, once at the assignment; base too).

The same over-approximation for a task a callee keeps in a module value (task-borrows-kept): the call's own write of `kept` counts as the kept task's, so `spawnKept()` twice, or a read of `kept` after it, is `REF013` (`design/reviews/repros/task-borrows-kept/twice.fa`), and so is such a call in a loop from its second round, a callee that only replaces the kept value (`kept = []`) called twice, and at the top level a method `mutates self` of a top-level value that may hold a task called twice (`design/reviews/repros/task-borrows-kept/review-1/c1-callees.fa` line 80, `design/reviews/repros/task-borrows-kept/review-1/c2-callees.fa` lines 74–75, `design/reviews/repros/task-borrows-kept/review-1/f1-top-level-parameters.fa` lines 19–21; the writes don't say whether a parameter's or the callee's own effect made them).

A callee keeping a task through a callback given to a built-in (`[1, 2].map((_item) => spawnKept())`) leaves no task pending (`design/reviews/repros/task-borrows-kept/review-1/d1-callbacks.fa` line 26: only declared functions and function values are asked, so that `kept.push(start increment())` stays the direct form). A store's hint "declare what it uses where the task is stored" can't be followed through a guard or a channel; a guard storing into a mutex local of the function is judged as storing outside it (`task-every-holder-errors.fa` lines 161 and 171), since the mutex's copies aren't followed.

**A call that stores a task can hold a synchronous module write too long.**
In `design/reviews/repros/safety2-siblings/synchronous-write.fa`, `add` updates `total` itself and stores a task that never touches it. The analyzer applies all of the call's module writes to the stored task, so it refuses the following read with `REF013`. Distinguish changes the stored task can make from changes that finish during the call.

**An awaited task that stored a task in a module array still counts as changing it (`REF013`; pre-existing, found by js-task-holder-owner, 2026-12-11).**
`moving` pushes `start work("x")` into the module array `moved`; the top level awaits `let mover = start moving()`, then reads `moved.length`: `REF013` "`moved` is modified by the task started on line 10, which may still run", though `mover` has ended and `work` does not change `moved` (with an `Array<Integer>` it is accepted): `design/reviews/repros/js-task-holder-owner/awaited-starter-storing-tasks.fa`. The fixture `task-owned-by-its-holder.fa` reports through a channel around it.

**After `await take()` at module level, where `take` pops a task from a module-level array, the next write to the array is `REF013`.**
`workers.push(start work())`, `console.log(await take())`, `workers.push(…)`: "`workers` is modified by the task started on line 14, which may still run", also when `take` drops the task without awaiting it (`design/reviews/repros/cancelled-fresh-tasks/engineer/module-take-ref013.fa`). The fixture `cancel-outside-flow.fa` gives each scenario its own array for it.
