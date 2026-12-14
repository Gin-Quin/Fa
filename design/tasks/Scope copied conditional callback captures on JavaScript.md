---
status: backlog
priority: Non classée
area: Effects
tags:
  - javascript
  - ownership
  - closures
  - effects
---

# Scope copied conditional callback captures on JavaScript

**Keep the copied capture in scope for a conditional callback on JavaScript.** In `design/reviews/repros/safety1-effects/conditional-index.fa`, Bun raises `ReferenceError` on `values$copy` inside the selected lambda. Native prints `one` from the saved copy. Removing the redundant `catch` also prints `one` on Bun.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
