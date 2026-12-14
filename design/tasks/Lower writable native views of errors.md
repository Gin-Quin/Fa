---
status: backlog
priority: Non classée
milestone: beta
area: Calls
tags:
  - native
  - codegen
  - checks
  - calls
---

# Lower writable native views of errors

**Native compilation rejects a writable object view of an error payload.** `change(item)` with a `Failure.Missing` argument and an `Item` parameter that changes its `value` field prints `99` on Bun. Native lowering reports that changing a value through a parameter of a wider type is unsupported. See `design/reviews/repros/alpha-types/structural-change.fa`.
