---
status: backlog
priority: Non classée
area: Tooling
tags:
  - cli
  - tooling
ids:
- D7
---

# Preserve file and line information in backtraces

**D7 — Keep file and line information in backtraces** (owner, 2026-12-13). Compare `split-debuginfo = "unpacked"` with the current `line-tables-only` baseline on a representative rebuild. Check total writes, elapsed time and backtrace locations in both dev and test builds before changing defaults.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
