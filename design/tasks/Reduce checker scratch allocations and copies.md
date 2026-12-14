---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - ownership
  - performance
---

# Reduce checker scratch allocations and copies

**Checker scratch/copy churn (2–4 days; hypothesis 4–9% CPU).** Measure bounded per-worker reuse of transient node tables and buffers after interface publication; distinguish retained language-server sessions. Pipeline/other analyzer helpers are 9.90%, shared runtime/library costs 17.55% (not all allocation). Keep global/local type identity and sink lifetimes sound.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
