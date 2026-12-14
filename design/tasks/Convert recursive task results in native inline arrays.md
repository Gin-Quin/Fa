---
status: backlog
priority: Non classée
milestone: beta
area: Tasks
tags:
  - native
  - concurrency
  - collections
  - tasks
  - recursion
---

# Convert recursive task results in native inline arrays

**A recursive task result in an inline array needs a native conversion.**
With `type Node = { children: Array<Task<Node>>, value: Integer }`, returning `[start child(2)]` as `InlineArray<Task<Node>, 3>` fails to convert the task even when `child` returns `Node` and borrows nothing. It should work as it does with `Array<Task<Node>>`.
