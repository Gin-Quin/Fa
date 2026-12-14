---
status: backlog
priority: Non classée
area: Performance
tags:
  - ownership
  - checks
  - performance
---

# Avoid copying names in reach analysis

**Minor: `reach_component` copies the names it is given (`symbols.to_vec()`) instead of borrowing them** (closure-escape task 1c review, round 2).

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
