---
status: blocked
priority: P1
milestone: alpha
area: Reactivity
depends-on: ["[[Record each borrowed place in destructuring patterns]]"]
tags:
  - references
  - native
  - javascript
  - checks
  - ownership
  - reactivity
---

# Track external references in derived values

**A `derived` value reading a reference made outside it stays stale (for the owner; found by reactive-refusals, 2026-12-10).**
`use head = names[0]` then `derived both = "{head} {tick}"` in the entry function, `names = ["replaced…"]`, `tick = 1`: Bun prints the first string twice, as a `watch` block did before Q3 refused it (`REF023`, `watch_reads_outer_reference`). Refusing it the same way (one more `ReactiveBody` in that predicate, the message already has a `derived` form) is the likely answer; the owner decided Q3 for `watch` only. Program: `design/reviews/repros/reactive-refusals/derived-outer-reference.fa`.

On `1a904fba1` the same program also reads a released array element when the native derived value recomputes. Valgrind reported an invalid read in `fa.derived` after `fa_array_free` on leak-check builds at both `-O0` and `-O3`. Apply the [reference invalidation rule](../../documentation/advanced/owned-references.md) to a derived computation that can run after the place changes.

Review identified three additional forms on the base and the proposed change. A [pattern binding reached through a helper](../reviews/repros/alpha-derived/when-call.fa), a [reference with multiple origins](../reviews/repros/alpha-derived/alias-join.fa) and a [pool reference parameter](../reviews/repros/alpha-derived/parameter-pool.fa) can still read invalid data during reevaluation. Check every possible borrowed origin. Keep independent copies and references whose storage is stable valid. Require stability for every possible origin of an outside reference in either observer kind. Read the evaluated origins at binding, including when a source is later rebound. Wait for the missing pattern places before completing the shared check.
