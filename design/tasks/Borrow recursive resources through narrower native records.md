---
status: backlog
priority: Non classée
area: References
tags:
  - native
  - ownership
  - types
  - references
  - recursion
---

# Borrow recursive resources through narrower native records

**Borrow a recursive resource through a narrower record on native.** A stored conversion transfers the selected fields. A borrowed view needs to retain each original resource and free only its temporary nodes. Native lowering refuses this case in `design/reviews/repros/safety3-records/borrow.foreign.fa`.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)
