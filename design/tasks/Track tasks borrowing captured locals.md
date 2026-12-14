---
status: backlog
priority: Non classée
milestone: alpha
area: Tasks
tags:
  - ownership
  - concurrency
  - closures
  - tasks
ids:
- E3l
---

# Track tasks borrowing captured locals

Track tasks over captured locals in `do { let owner = …; function spawn = () => start measure(owner); spawn() }`.
