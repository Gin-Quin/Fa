---
status: backlog
priority: Non classée
milestone: release
area: Closures
tags:
  - concurrency
  - ownership
  - checks
  - closures
---

# Choose diagnostics for detached unique captures

**A detached task capturing a unique value: `CONC017` or `MEM003`? (the architect's follow-up of task 44, 2026-12-02).** `concurrency.md:165` says `MEM003`, the analyzer reports `CONC017`: keep one code and correct the other (the lead's call).
