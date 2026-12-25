---
status: done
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

## Result

- **Designs** · The [IR](../intermediate-representation.md#ownership-and-cleanup) specifies transfers, selections, cleanup and recursive layouts. The [checker](../checker.md#8-level-3), [lowering](../lowering.md#5-ownership) and [JavaScript](../javascript-output.md#33-statements-and-values) notes say where each rule is decided.
- **Diagnostics** · Each code of the [level 3 table](../checker.md#diagnostics-of-level-3) has a [case](../../packages/checker/tests/cases/) or a [program](../../conformance/level-3/) that expects it.
- **Documentation** · Every example that runs at level 3 is checked. The examples still marked `planned` need a later level.
- **Independent audits** · Two reviews looked for wrong answers in references and effects, then in moves and destruction. Generated programs compared both engines with a model in Python. The [journal](../journal.md#level-3-complete) lists what they found.
