---
status: backlog
priority: Non classée
milestone: beta
area: Reactivity
tags:
  - calls
  - reactivity
  - closures
---

# Distinguish callback arguments from state read by the callee

Apply a callback's mutation effects to the arguments it can receive. A callee may also read unrelated module values or captured local state.

**Module values.** A callee that only reads a `derived` value counts as one that may pass the `state` values it reads to a function given (`lambda_argument_effects` over `module_values_used`): `fill((list) => { list.push("x") })`, with `fill` reading `long.length` and giving its own local, is `EFF001` "mutates `names`" (and `REF012`/`REF013` in a loop over `names`), as a callee naming a `mutable` value already is (ref013-reactive-values review 1; `design/reviews/repros/ref013-reactive-values/review-1/d01-derived-read-lambda-effects.fa`, `design/reviews/repros/ref013-reactive-values/review-1/d03-mutable-read-lambda-effects.fa`).

**Captured local state.** A local function also overestimates callback effects when it reads a local `state` (or `derived`) value, since reactive-aliasing-leftovers counts the local `state` values it captures: `fill((list) => { list.push("x") })` loses the known length of `names` (`REF001` for a `use first = names[0]` held, `REF012`/`REF013` in a loop over it; `design/reviews/repros/reactive-aliasing-leftovers/review-1/p08-local-effects.fa`, `design/reviews/repros/reactive-aliasing-leftovers/review-1/p01-local-capture-lambda-parameter.fa`).

Both refusals are conservative and lower priority.
