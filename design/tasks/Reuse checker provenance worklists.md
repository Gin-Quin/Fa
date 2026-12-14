---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - ownership
  - performance
ids:
- O35
---

# Reuse checker provenance worklists

**Checker provenance worklist reuse, O35 (1–3 days per slice; hypothesis 2–5% CPU).**
Reuse evaluated producer/read/reference lists and avoid storing proven-empty origin state. Primitive borrowed values still carry owner contracts; type-only pruning is unsound. `record_value_origins` has 1.61% exclusive /8.80% inclusive cost. Require stable ownership semantics, the full reference matrix and P10 diagnostics.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
