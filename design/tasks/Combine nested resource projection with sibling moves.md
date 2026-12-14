---
status: backlog
priority: Non classée
milestone: beta
area: References
tags:
  - ownership
  - references
---

# Combine nested resource projection with sibling moves

**Combine a nested resource projection with a sibling move.** A narrower view of a resource borrows the containing record so its destructor sees all its fields. This also prevents transferring a separate unique sibling in the same conversion. `design/reviews/repros/safety3-records/mixed.foreign.fa` is refused with `MEM003`; project the data explicitly and transfer the sibling separately.
