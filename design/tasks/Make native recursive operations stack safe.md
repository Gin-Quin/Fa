---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - native
  - ownership
  - recursion
  - tests
ids:
- WP1
---

# Make native recursive operations stack safe

**Recursive operation safety.**
Under memory-management §Recursive types / §Native and WebAssembly, explicit copy/drop must support arbitrary finite depth without native stack overflow; construction and consuming walks move, nonconsuming walks borrow. Include the lead's 200,000-node list regression. This is part of O8/O9/O12/O13/O34 acceptance; do not transplant the old implicit-recursive-copy predicate.

For WP1, close `js-million-copy` on all LLVM targets and `js-deep-values` on WebAssembly. Audit the unbounded copy, equality and formatting helpers against those fixtures.
