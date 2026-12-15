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

A [returned pair used in a map literal](../reviews/repros/alpha-projections/map-pair.foreign.fa) contains a record with its own destructor. The map keeps only a plain projection. The [temporary owner](../../documentation/advanced/memory-management.md#lifetimes-and-destruction) must stay whole and print `row` before the size 1. Native O0 and O3 do so on `699e69655`. Bun and Node omit `row`, with or without an explicit copy, including for a growing map. Writing the tuple directly around the call returning the record works.

[Copying the projected pair](../reviews/repros/alpha-projections/tuple-copy.foreign.fa) or [a returned record](../reviews/repros/alpha-projections/record-copy.foreign.fa) loses the same line before 42. Removing `copy` fixes only the record case. A record stored in a local and copied later must survive the projection and print `row` after 42. That case works on all four builds.
