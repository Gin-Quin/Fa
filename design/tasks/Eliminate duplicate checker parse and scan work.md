---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - performance
---

# Eliminate duplicate checker parse and scan work

**Checker duplicate parse/scan/name work (3–5 days; hypothesis 4–7% CPU).** At 2,000 files, 1,710 trees are parsed again after the 128 MiB cache. Preserve complete graph edges while reusing name IDs/parents or making the first dependency scan lighter. Lexer alone is 5.21% of instructions; removing the extra parse has only a bounded five-point whole-process budget.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
