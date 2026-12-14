---
status: backlog
priority: Non classée
area: Ownership
tags:
  - checks
  - ownership
ids:
- M8
- WP6
---

# Introduce MEM004 as a hint for whole bindings

Introduce MEM004 as a hint for whole bindings. Test overlapping fixes through the CLI. See the [ownership plan](../reviews/ownership-branch-verdict-2026-11-25.md#5-the-plan-i-recommend).

After M8, migrate fixtures (M9–M11) before [making MEM004 an error](Enforce%20MEM004%20as%20an%20error.md) (M12). Decide separately how to handle borrowed sources (`invalidates <parameter>`), path liveness and partial moves, escaping captures, generic conditions and built-in constructions. Port individual changes from `refs/archive/feature/ownership`.
