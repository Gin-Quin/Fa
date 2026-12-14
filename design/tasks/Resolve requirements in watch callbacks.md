---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - calls
  - native
  - closures
  - reactivity
---

# Resolve requirements in watch callbacks

**A local function called by a watch cannot read a requirement on native.**
In [requirements.fa](../reviews/repros/safety4-observers/requirements.fa), Bun prints `5 0`. Native rejects the requirement at the call. Keep the provided value available when lowering the observer.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
