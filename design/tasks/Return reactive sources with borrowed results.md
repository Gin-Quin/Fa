---
status: backlog
priority: Non classée
milestone: alpha
area: Reactivity
tags:
  - ownership
  - reactivity
ids:
- R5
depends-on:
  - "[[Pass hidden reactive sources on JavaScript]]"
  - "[[Pass hidden reactive sources on native]]"
---

# Return reactive sources with borrowed results

Return the source of a reference alongside the reference from a call.

Reactivity gaps — one design, decided by Fable on 2026-12-09 ([original reactivity questions](../archive/decisions-2026-12-13.md#the-reactivity-gaps-three-decisions-and-three-questions-architect-wave-k-2026-12-09); report and programs `fa-lead/reports/architect-reactivity-gaps.md`, `design/reviews/repros/architect-reactivity-gaps/`).
