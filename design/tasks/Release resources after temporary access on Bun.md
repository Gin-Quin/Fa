---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - javascript
  - concurrency
  - ownership
  - calls
  - types
  - tasks
---

# Release resources after temporary access on Bun

Track temporary owners across field, method and indexed access, including when a call receives only a converted value. Release the owner exactly once after the access.

Leaks on Bun: `makeBox(5).resource.describe()`, `when makeBox(6).resource is`, `(make(14), 1)[1]`, `let { count } = makeBox(11)`, a `Map`'s `map` result read through `.size` (`temporary_access` accepts `Array#length` and `Array#capacity` only; `design/reviews/repros/js-temporary-fact/review-2/map-forms.foreign.fa`) (`async-await`, `optional-field-moves`, `access-forms`, `conditions-and-returns`). `show(if flag { a } else { b })`, which natively destroyed the local read through the conditional twice, is refused since conditional-argument-value (`MEM003`: `conditional-locals.foreign.fa`); `console.log("if", if show(make(30)) > 0 { show(make(31)) } else { 0 })` is refused ("printing a value of type `Void`"). Review cases in `design/reviews/repros/js-temporary-fact/review-1/`.

**On JavaScript, a temporary resource read through `.value.toString()` in an argument is never destroyed.** `(try make(value)).value.toString()` as an argument of a detached start: natively `drop 6`, Bun never (`(try make(6)).value` alone is destroyed). Not tried outside a detached start. `design/reviews/repros/js-detached-leftovers/review-1/contexts.foreign.fa` (`failing(6)`).

In [a lock on a field of a temporary](../reviews/repros/alpha-lock/temporary.foreign.fa), the outer owner must print `dispose true` after replacement while the guard is held, before `value 42`. At `5fff5e1ba` both Bun and Node omit this call. Native and WebAssembly print it. Check the outer owner independently of the two missing payload drops covered by [owned mutex stores](Implement%20owned%20Mutex%20stores.md).
