---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - strings
  - checks
  - diagnostics
ids:
- F17
---

# Avoid spurious diagnostics inside strings

A malformed JSON string in `@parseJson` should report the parse error without an extra Fa field declaration error inside the string.

See the [diagnostics audit](../reviews/diagnostics-2026-11-17.md#4-findings-ranked-by-how-much-they-hurt-a-user), F17, and [diagnostic style](../decisions.md#diagnostics-give-one-actionable-fix-per-mistake).

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
