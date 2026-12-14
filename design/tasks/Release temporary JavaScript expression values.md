---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - closures
  - codegen
  - ownership
---

# Release temporary JavaScript expression values

**Expression body temporaries on JavaScript (pre-existing; found by the review of js-temporary-fact, 2026-12-09, programs in `design/reviews/repros/js-temporary-fact/review-1/`).**
An expression body (a function or lambda `=> when give(n) is { … }`) has no guard frame: its `when` subjects are never destroyed (`expression-bodies.foreign.fa`; the fix is to generate an expression body under `guarded`).

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)
