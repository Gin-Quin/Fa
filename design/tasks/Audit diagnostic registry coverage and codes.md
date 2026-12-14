---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - tests
  - checks
  - diagnostics
ids:
- WP8
---

# Audit diagnostic registry coverage and codes

*The registry* (§1, §6): 34 codes never emitted, 9 never tested, 33 of 434 documented; per-code table: 103 to reword, 12 wrong, 29 missing, 5 dead. One printed code scheme (open: the area codes `MEM004` or the `E-…`/`W-…` names), one code per parser error class, every code documented and reachable by `fa help <code>`.

WP8 — Account for every pending code and enforce the registry contract.

See the [diagnostics audit](../reviews/diagnostics-2026-11-17.md) and [diagnostic style](../decisions.md#diagnostics-give-one-actionable-fix-per-mistake).

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
