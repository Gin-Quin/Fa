---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - concurrency
  - ownership
  - reactivity
---

# Drop module facts once per await

an `await` scans the module-level facts twice (`tasks.rs`, `forget_module_facts` then `forget_reactive_facts(FLUSHED)`, the same loop twice: one drop would do).

Reactivity gaps — one design, decided by Fable on 2026-12-09 ([original reactivity questions](../archive/decisions-2026-12-13.md#the-reactivity-gaps-three-decisions-and-three-questions-architect-wave-k-2026-12-09); report and programs `fa-lead/reports/architect-reactivity-gaps.md`, `design/reviews/repros/architect-reactivity-gaps/`).

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
