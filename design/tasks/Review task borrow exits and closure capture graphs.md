---
status: backlog
priority: Non classée
area: Analyzer
tags:
  - closures
  - concurrency
  - references
  - analyzer
---

# Review task borrow exits and closure capture graphs

**E3l's size and CE1b's capture graph (lead, 2026-12-02).**
The task-borrow exits and the call fact landed at analyzer net +398 lines, above the estimate (`reports/task-borrows-escape.md`). A read-only simplification review (is there one scope-exit mechanism for references and task values? can the call fact share the kept-parameter worklist?) of E3l and CE1b's capture graph remains open; recheck against the intervening task-borrow changes before proposing a simplification.

[Compiler costs and remaining ownership cases](../todo.md#Compiler%20costs%20and%20remaining%20ownership%20cases)
