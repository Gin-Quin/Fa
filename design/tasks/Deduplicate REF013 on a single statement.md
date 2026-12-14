---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - checks
  - references
  - concurrency
  - reactivity
---

# Deduplicate REF013 on a single statement

**Two `REF013` on one statement (lender-module-values).** `await printAll(names)` while a started task that clears `names` may still run is refused by the task rule and by the lender rule (`design/reviews/repros/architect-lender-parameters/direct.fa`): one would do.

[Reactive calls and aliasing](../todo.md#Reactive%20calls%20and%20aliasing)
