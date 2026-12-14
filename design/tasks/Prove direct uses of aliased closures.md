---
status: backlog
priority: Non classée
area: Calls
tags:
  - closures
  - concurrency
  - ownership
  - calls
---

# Prove direct uses of aliased closures

**Closed forms: precision added back on demand (closure escape, task 1; decided by Fable, 2026-12-02).**
A closure borrows only in a direct position (`is_direct_use`), so these now copy and are checked where they are named: a local alias of a block-level function only called (`let callback = read; callback()` with a captured reference is `MEM004`), an `if` or `when` value, a parameter put in a local list or object and called there. Add each back as one closed form with its proof, when a program needs it.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
