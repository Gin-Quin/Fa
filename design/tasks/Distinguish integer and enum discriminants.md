---
status: backlog
priority: Non classée
milestone: beta
area: Runtime
tags:
  - types
  - unions
  - checks
  - runtime
---

# Distinguish integer and enum discriminants

**Discriminants of integer literals or enumeration members are refused.**
`{ class: 1, … } | { class: 2 | 3, … }` and `{ color: Color.red, … } | { color: Color.green | Color.blue, … }` are `TY040`, though the unions page accepts "the same field with literal types that don't overlap" (`is_literal_union`, `literal_sets_disjoint` in `types/union.rs`). Program: `design/reviews/repros/js-union-is/review-1/literal-discriminants.fa`.
