---
status: backlog
priority: Non classée
area: Tasks
tags:
  - closures
  - checks
  - concurrency
  - tasks
---

# Separate factory inputs from captured module values

**A module-level value only given to the call that makes a function value counts as used by it (false refusal; review 1 of function-values-by-set, 2026-12-10; unchanged by unknown-code-is-everything).**
`changeWith(measure(lists), lists)` or `let made = measure(lists)` then `changeWith(made, lists)`, `measure` returning a closure over its own copy: `REF013`, accepted before; the walk of the expression can't tell an argument from a lambda's live read (`design/reviews/repros/exclusive-unknown-functions/review-1/call-result-names-changed.fa` line 21, `design/reviews/repros/exclusive-unknown-functions/review-1/let-module-argument.fa` line 22).

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)
