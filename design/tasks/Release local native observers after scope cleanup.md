---
status: todo
priority: P1
milestone: alpha
area: Reactivity
tags: [native, reactivity, ownership, performance]
depends-on: ["[[Close escaped subscriptions at scope exit]]", "[[Register conditional and repeated native watches]]"]
---

# Release local native observers after scope cleanup

**Native reactive sources still retained too long (follow-ups of native-scope-frees-reactive, 2026-12-11).**
A `watch` that is its block's last statement, or whose `Subscription` is used, is disposed at scope exit but freed only at program end. Free it at scope exit alongside the JavaScript fix. A `state` field's source is now owned by its object and made only during observer computation (state-field-source-release); relation-side sources are children of that object source (relation-side-source-in-object). Those completed changes are not remaining program-lifetime leaks.

Stop each observer at its proper position in reverse cleanup order. Release its storage only when no remaining cleanup can use the subscription. In the [earlier holder](../reviews/repros/alpha-watch/earlier.foreign.fa), the holder calls `stop()` after the observer’s cleanup. Preserve that order and the pending and running observer safeguards. Check bounded retention across many scope exits without a flush and run Valgrind at both optimization levels.
