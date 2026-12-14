---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - javascript
  - native
  - reactivity
---

# Notify state changes through function values

**On every engine, a `watch` doesn't run again after a function value changes the `state` value it was given.**
`names 2` is never printed after `callback(names)` pushes (Bun and native alike; the direct call prints it). Programs: `design/reviews/repros/native-started-view/review-5/state-through-value-sync.fa`, `design/reviews/repros/native-started-view/review-5/value-flush-module.fa`, `design/reviews/repros/native-started-view/review-5/state-direct.fa` (the direct twin); the three are `REF013` on 2026-12-10 (a `state` value lent to a call that may wait or run a function value); with a `state` local the defect still shows, on Bun and natively: the direct call prints `names 2` after the turn, the call through the value never does (`design/reviews/repros/cleanup-2026-12-10c/state-through-value-local.fa`, cleanup audit 2026-12-10c).

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
