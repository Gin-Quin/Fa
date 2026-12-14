---
status: backlog
priority: Non classée
area: Calls
tags:
  - types
  - checks
  - calls
---

# Exclude uncalled function fields from unknown effects

**A value holding a function that the callee never runs is unknown code (false refusals; unknown-code-is-everything, 2026-12-10).**
A call that changes a place not proved local is refused when the callee names, or is given, a value whose type holds a function, even if it never calls it: `counter.increment()` on a module-level `Counter` with a `format` field (`me-1.fa`, rewritten into a `main`), `setHandler(button, …)` (`fp-3.fa:10`), `register(callbacks)` (`design/reviews/repros/links-1a-2/closure-store-param.fa`), a function reading only the data of a `let` record holding a function (`function-value-uses-changed-accepted.fa`, rewritten). Narrowing to the values a body calls needs a mark in the set (the flag weighed by the architect): measure how often it bites first.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)
