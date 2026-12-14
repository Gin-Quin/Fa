---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - performance
---

# Reduce checker AST access costs

**Checker AST access (2–4 days; planning hypothesis 4–8% CPU).** Reduce repeated borrowed view/id/children/name decoding and child-vector materialization; shared AST/syntax helpers are 14.74% of the audit's instructions. Reuse scan-produced parents/read facts with compact per-unit storage. Preserve 512 MiB and deterministic diagnostics; analysis-pass changes belong to O35 after semantics.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
