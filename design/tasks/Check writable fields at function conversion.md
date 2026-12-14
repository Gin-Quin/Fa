---
status: backlog
priority: Non classée
area: Calls
tags:
  - types
  - checks
  - calls
---

# Check writable fields at function conversion

**Check a writable field at function conversion.**
A wider parameter permits an incompatible write to `inner` through an adapter. Report `STR004` at conversion as for the direct call. Both Bun and native still print `changed big 0` for `design/reviews/repros/native-value-conversions/review-1/nested-change.fa`. Compare `design/reviews/repros/native-value-conversions/review-1/nested-value-call.fa`.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)
