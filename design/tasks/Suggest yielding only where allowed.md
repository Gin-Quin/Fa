---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - concurrency
  - diagnostics
  - references
  - reactivity
---

# Suggest yielding only where allowed

**The long-turn warning advises `await Task.yield()` where it is `REF012` (loop-keeps-thread, 2026-12-10; the architect's follow-up 1).** A loop over a module-level value other tasks may change keeps the thread; the dev profile's "a task kept the thread for N ms" should name the remedy there, "loop over a copy" (one message, native and JavaScript).

[Reactive calls and aliasing](../todo.md#Reactive%20calls%20and%20aliasing)
