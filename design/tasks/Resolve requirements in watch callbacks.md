---
status: backlog
priority: Non classée
milestone: beta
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
