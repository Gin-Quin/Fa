---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - reactivity
  - ownership
depends-on:
  - "[[Define unique guard and subscription lifetimes]]"
  - "[[Close escaped subscriptions at scope exit]]"
---

# Allow moves after subscription stop

**A stopped subscription still stops a move (E3e, 2026-12-02; conservative).**
A `watch` given to a subscription counts as a reader of what it reads until the end of the function, even after `subscription.stop()` on every path, a stop through another binding (`let kept = subscription`, `kept.stop()`), or a subscription that never leaves a scope that ended: the move of a value that can't be copied it read is `MEM002` (`design/reviews/repros/moved-owner-still-read/review-2/subscription-ended.fa`, `design/reviews/repros/moved-owner-still-read/review-2/aliased-stop.fa`; `design/reviews/repros/moved-owner-still-read/review-1/stopped-watch.fa`). The flow has "consumed on some path" (`flow.consumed`), not "stopped on every path", nor the identity of a subscription value; accepting them needs both (a stop on one branch must stay refused: `design/reviews/repros/moved-owner-still-read/review-2/conditional-stop-freed.fa` crashes natively when accepted).
