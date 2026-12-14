---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - native
  - collections
  - codegen
  - ownership
---

# Lower repeated inline array lookups on native

**Lower a second lookup in an inline array on native.**
In [inline.foreign.fa](../reviews/repros/safety5-nested/inline.foreign.fa), Bun prints `read 9` then `drop 9`. Native refuses the inner lookup of an `InlineArray`.
