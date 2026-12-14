---
status: blocked
priority: P1
milestone: alpha
area: Ownership
depends-on: ["[[Mutate the stored entry through native collection calls]]"]
tags:
  - native
  - collections
  - types
  - ownership
---

# Preserve borrowed optional lookup owners

**Preserve the owner of a borrowed optional lookup passed to a function.**
In [borrowed-argument.foreign.fa](../reviews/repros/safety5-nested/borrowed-argument.foreign.fa), native prints `drop 10` before `end` and again when the array goes out of scope. Bun releases it once after `end`. The argument of `read` borrows the element.

First preserve [the analyzer’s loan information](Preserve%20loans%20from%20collection%20calls%20in%20the%20analyzer.md) and [the stored entry’s address](Mutate%20the%20stored%20entry%20through%20native%20collection%20calls.md). A borrowed argument can rely on the owner only while nothing invalidates the element.

The same double destruction occurs after [borrowing the result of a pool insertion](../reviews/repros/alpha-borrowed/added.foreign.fa). On `1a904fba1` native prints `drop 30` before and after `end`. Bun and the plain native call print it only after `end`. Follow the return contract for every borrowed collection result, including insertion.
