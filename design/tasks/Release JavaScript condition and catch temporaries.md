---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - javascript
  - ownership
---

# Release JavaScript condition and catch temporaries

An `if`, `when` or `while` condition and a `catch`'s expression are regions natively, not on Bun (destroyed after the body, or for the last `while` round only: `conditions-and-returns.foreign.fa`, `catch-and-throw.foreign.fa`, `loops-and-exits.foreign.fa`; `region` of `generate/objects.rs` applies). Review cases in `design/reviews/repros/js-temporary-fact/review-1/`.
