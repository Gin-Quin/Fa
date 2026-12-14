---
status: backlog
priority: Non classée
area: Tasks
tags:
  - patterns
  - concurrency
  - references
  - tasks
---

# Narrow pending task origins for pattern and catch bindings

**A pattern or `catch` binding designates every placed pending task (false refusal, sound; task-borrows-every-holder review 1, 2026-12-09).**
Giving such a binding of a type that may carry a task to a declared function (`hold_given_tasks`) holds every placed pending task outside, so a write after their block is `REF013`. It should designate the tasks of its subject (none for a parameter), every pending task only when the subject is unknown, as a `for` variable does since task-borrows-module-effects (`design/reviews/repros/task-borrows-every-holder/review-1/f4-generic-item.fa` is accepted since then).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
