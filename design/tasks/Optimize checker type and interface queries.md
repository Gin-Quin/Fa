---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - types
  - performance
---

# Optimize checker type and interface queries

**Checker type/interface queries (3–5 days; hypothesis 4–9% CPU).**
Profile concrete callers and hit rates before narrowing repeated symbol/type work or compacting publication. Type helpers are 23.82%; interface publication is 8.70% inclusive. P9 cache-clear removal already exists; do not cache incomplete or context-dependent results. The gain ranges overlap and are not accepted speedups; targeted pass reuse alone does not promise the 20% goal.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
