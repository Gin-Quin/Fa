---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - calls
  - reactivity
---

# Separate module reads from callback arguments

Conservative rejection (lower priority) — a callee that only reads a `derived` value counts as one that may pass the `state` values it reads to a function given (`lambda_argument_effects` over `module_values_used`): `fill((list) => { list.push("x") })`, with `fill` reading `long.length` and giving its own local, is `EFF001` "mutates `names`" (and `REF012`/`REF013` in a loop over `names`), as a callee naming a `mutable` value already is (ref013-reactive-values review 1; `design/reviews/repros/ref013-reactive-values/review-1/d01-derived-read-lambda-effects.fa`, `design/reviews/repros/ref013-reactive-values/review-1/d03-mutable-read-lambda-effects.fa`).

[Compiler costs and remaining ownership cases](../todo.md#Compiler%20costs%20and%20remaining%20ownership%20cases)
