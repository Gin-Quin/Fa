---
status: blocked
priority: P3
milestone: alpha
area: Documentation
tags: [documentation, level-3, design, tests]
ids: []
depends-on:
  - "[[Run destructors on each scope exit]]"
  - "[[Support recursive owned types]]"
  - "[[Check required and provided values]]"
  - "[[Preserve contracts across mutations]]"
---

# Review level 3 diagnostics and implementation notes

## Acceptance

Compare ownership, reference, effect and destruction examples with the checker, IR and both engines. Update the [implementation notes](Revise%20the%20implementation%20notes%20of%20the%20documentation.md) and later-level diagnostics. Run the website checks alongside the [component checks](../compiler-architecture.md#tests-by-component).
