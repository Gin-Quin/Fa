---
status: backlog
priority: Non classée
milestone: alpha
area: References
tags:
  - ownership
  - references
  - recursion
---

# Agree on recursive destruction order

**Agree on recursive destruction order.** In `design/reviews/repros/safety3-records/order.foreign.fa`, Bun drops the innermost child first (5, 6, 3, 4), native follows the last edge iteratively (3, 4, 5, 6). Both drop the root fields last (1, 2). See [reverse field order](../../documentation/advanced/concurrency.md#javascript).

In [a chain without any projection](../reviews/repros/alpha-drops/recursive-fields.foreign.fa), `ticket` precedes `next` in the declaration. On `2a9245a89` native, wasm and native-freestanding release 1, 2, 3 at O0 and O3. Releasing the last field first would give 3, 2, 1. Reconcile this with [the recursive conversion test](../../packages/cli/tests/programs/record-conversion-recursive.foreign.fa), which currently expects 1, 3, 5 for the retained fields, and keep deep chains stack safe. Vary the position of the recursive child and check root, siblings and all descendants.
