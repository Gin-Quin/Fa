---
status: backlog
priority: Non classée
milestone: alpha
area: Reactivity
tags:
  - references
  - reactivity
ids:
- R6
depends-on:
  - "[[Notify writes through collection element aliases]]"
  - "[[Notify writes through rebindable reactive aliases]]"
  - "[[Track reactive relations through found elements and owner fields]]"
  - "[[Return reactive sources with borrowed results]]"
---

# Clean up reactive reference sources

Implement cleanup for reactive reference sources.

Reactivity gaps — one design, decided by Fable on 2026-12-09 ([original reactivity questions](../archive/decisions-2026-12-13.md#the-reactivity-gaps-three-decisions-and-three-questions-architect-wave-k-2026-12-09); report and programs `fa-lead/reports/architect-reactivity-gaps.md`, `design/reviews/repros/architect-reactivity-gaps/`).
