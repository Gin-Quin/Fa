---
status: backlog
priority: Non classée
area: Ownership
tags:
  - native
  - ownership
  - recursion
---

# Make native recursive operations stack safe

**Recursive operation safety.**
Under memory-management §Recursive types / §Native and WebAssembly, explicit copy/drop must support arbitrary finite depth without native stack overflow; construction and consuming walks move, nonconsuming walks borrow. Include the lead's 200,000-node list regression. This is part of O8/O9/O12/O13/O34 acceptance; do not transplant the old implicit-recursive-copy predicate.

[Ownership and callable implementation work](../todo.md#Ownership%20and%20callable%20implementation%20work)
