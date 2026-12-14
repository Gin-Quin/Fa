---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - javascript
  - types
  - checks
  - diagnostics
---

# Reject imprecise pinned enumerations on JavaScript

Bun prints a pinned enumeration value above 2^53 rounded (`9223372036854775807` prints `9223372036854776000`, [program](../reviews/repros/native-completeness/range-enum-get-probe.fa)): refuse it on JavaScript like `E-NUM-19`.

[3. Completeness](../todo.md#3.%20Completeness)
