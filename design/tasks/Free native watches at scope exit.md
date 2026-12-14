---
status: backlog
priority: Non classée
area: Performance
tags:
  - native
  - reactivity
  - ownership
  - performance
---

# Free native watches at scope exit

**Native reactive sources still retained too long (follow-ups of native-scope-frees-reactive, 2026-12-11).**
A `watch` that is its block's last statement, or whose `Subscription` is used, is disposed at scope exit but freed only at program end; fix it with [JavaScript subscription lifetime](Close%20escaped%20subscriptions%20at%20scope%20exit.md). A `state` field's source is now owned by its object and made only during observer computation (state-field-source-release); relation-side sources are children of that object source (relation-side-source-in-object). Those completed changes are not remaining program-lifetime leaks.

[4. Performance](../todo.md#4.%20Performance)
