---
status: backlog
priority: Non classée
milestone: beta
area: Reactivity
tags:
  - closures
  - reactivity
  - recursion
---

# Exclude fresh recursive state from local captures

Conservative rejection (lower priority) — a local function that calls the function it is declared in counts that function's `state` values as captured although the call makes new ones (`again(() => { values.clear() })`, `REF013`; `design/reviews/repros/reactive-aliasing-leftovers/review-1/p06-outer-recursion.fa`).
