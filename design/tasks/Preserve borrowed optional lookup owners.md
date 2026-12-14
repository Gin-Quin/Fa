---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags:
  - native
  - collections
  - types
  - ownership
---

# Preserve borrowed optional lookup owners

**Preserve the owner of a borrowed optional lookup passed to a function.**
In [borrowed-argument.foreign.fa](../reviews/repros/safety5-nested/borrowed-argument.foreign.fa), native prints `drop 10` before `end` and again when the array goes out of scope. Bun releases it once after `end`. The argument of `read` borrows the element.
