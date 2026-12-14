---
status: backlog
priority: Non classée
area: References
tags:
  - closures
  - ownership
  - references
---

# Deduplicate captured writes in immediate lambdas

**An immediately invoked lambda reports one captured-copy write twice (minor, E11 review round 6, 2026-12-03).**
`(() mutates values[..] => { final += 1 })()` inside an escaping closure, `final` made from a captured reference: `REF021` at the write and again at the call, since `replay_reference_writes` runs where the lambda is created and again in `apply_closure_effects` at its call; the program is refused either way. Replay at a call only for a local function (not a lambda, already replayed where it was created). Program: `design/reviews/repros/captured-reference-writes/review-6/lambda-negative.fa`.

[References held across operations](../todo.md#References%20held%20across%20operations)
