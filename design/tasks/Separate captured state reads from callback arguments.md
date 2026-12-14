---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - calls
  - closures
  - reactivity
---

# Separate captured state reads from callback arguments

Conservative rejection (lower priority) — a local function also overestimates callback effects when it reads a local `state` (or `derived`) value, since reactive-aliasing-leftovers counts the local `state` values it captures: `fill((list) => { list.push("x") })` loses the known length of `names` (`REF001` for a `use first = names[0]` held, `REF012`/`REF013` in a loop over it; `design/reviews/repros/reactive-aliasing-leftovers/review-1/p08-local-effects.fa`, `design/reviews/repros/reactive-aliasing-leftovers/review-1/p01-local-capture-lambda-parameter.fa`).

[Compiler costs and remaining ownership cases](../todo.md#Compiler%20costs%20and%20remaining%20ownership%20cases)
