---
status: backlog
priority: Non classée
area: Ownership
tags:
  - memory
  - ownership
---

# Unify owned data traversal

**After M5 (the category query, done 2026-11-25): one traversal of owned data.**
`owns_unique` and `consumes_parameter` walk owned data with their own recursion (`holds_move_only`), which reads every member of a named union whatever its mask and follows relation fields, where the category query does not. Decide whether they should read the same owned graph (a behaviour change of the engines: it needs its fixtures). See [type store ownership query](../archive/decisions-2026-12-13.md#ownership-categories-the-query-of-the-type-store-task-m5-2026-11-25).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
