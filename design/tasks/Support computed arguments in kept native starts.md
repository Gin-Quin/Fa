---
status: backlog
priority: Non classée
area: Tasks
tags:
  - native
  - calls
  - checks
  - tasks
---

# Support computed arguments in kept native starts

**Natively, a value the analyzer counts as a literal but native computes, or a computed value given through a function value, is refused at a kept started call that may hand back a task (since native-static-arguments; the other direct calls are `CONC018` since started-temporary-conc018).**
Three shapes reach the native refusal (`hands_back`, `lower/references.rs`: "a computed value given to a started call of a function that may hand back a task") while `fa check` accepts them and Bun runs them. A record holding a module constant (`let base = 3`, `start pass(Point { x = base, y = 2 })`: `design/reviews/repros/started-temporary-conc018/module-constant-field.fa`) is constant for `is_constant_expression` (the analyzer's literal test), but native doesn't lower a read of a module `let` as a constant (a `static` is). A call through a function value (`let through = pass`, then `start through(Point { x = seed, y = 2 })`) has no fact of the parameters its result uses; it is tested by `a_computed_value_lent_to_a_task_its_callee_may_hand_back_is_refused`, `packages/codegen-llvm/tests/checks.rs`. A computed value given to an optional parameter the handed-back task reads (`start pass(seed + 1)` with `extra: Integer?`: `design/reviews/repros/cleanup-2026-12-11b/widened-optional-computed.fa`, cleanup audit 2026-12-11b): `check_handed_back_temporaries` (`check/tasks/borrows.rs`) exempts a value whose own type is passed by value (`is_loaded` of an `Integer`), while native passes the widened optional by pointer: the parameter's type decides, and the check discards it. All three are false refusals, never a wrong result. The fixes: native reads a module constant from `Analysis::module_constants` as a constant, as it does a static; for a function value, the fact goes on the function type, or `CONC018` covers every computed temporary given through a value that may hand back a task.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)
