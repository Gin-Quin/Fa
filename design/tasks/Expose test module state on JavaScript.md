---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - javascript
  - reactivity
  - native
---

# Expose test module state on JavaScript

**A test file's module-level `state`, read by a test, is undefined on JavaScript (watch-batching-engines, 2026-12-10; on `main` `0fe9efdd` too).**
`fa test` of a package whose test file declares `state count = 0` and reads it in a test (`design/reviews/repros/watch-batching-engines/held.test.fa`): Bun stops with `ReferenceError: count is not defined` (`faTrack(count$s), count` in `$test`); native runs it. With it, a `watch` held by a module-level value of the test file (`kept.push(watch { … })`) lives on JavaScript after the test, while native disposes it when the test's body ends: settle one lifetime with the fix.

In `design/reviews/repros/native-element-subscription-stop/review-1/`, a package whose test file has its own top-level `state` and held `watch` (`package-module`): Bun `ReferenceError: top is not defined` (the `state` is a `let` of one `$init` function read from another).

[Exact Node/web ratchets and JavaScript follow-ups](../todo.md#Exact%20Node/web%20ratchets%20and%20JavaScript%20follow-ups)
