---
status: backlog
priority: Non classée
milestone: alpha
area: References
tags:
  - native
  - tests
  - types
  - references
  - recursion
---

# Test recursive members of wider native unions

**Test a recursive member of a wider union on native.** Even without a conversion, `design/reviews/repros/safety3-records/union-test.foreign.fa` prints `1 false` on native and the expected `1 true` on Bun. Match the recursive member's tag when testing the record type.

`design/reviews/repros/alpha-record-test/recursive-child.fa` also exercises `when`. At `af7830955`, native prints `false false` and `end` for the present child. Bun prints the expected `true false` and `node`.
