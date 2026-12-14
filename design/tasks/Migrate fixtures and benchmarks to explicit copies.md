---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - tests
  - checks
  - ownership
  - javascript
  - tooling
  - native
  - performance
ids:
- M9
- WP6
- M10
- M11
- M2
depends-on:
  - "[[Introduce MEM004 as a hint for whole bindings]]"
---

# Migrate fixtures and benchmarks to explicit copies

After M8, apply `fa check --fix`, compare with the archived branch and preserve expected output. Report copies that change complexity. See the [ownership plan](../reviews/ownership-branch-verdict-2026-11-25.md#5-the-plan-i-recommend).

- M9 covers analyzer fixtures.
- M10 covers CLI and JavaScript fixtures.
- M11 covers LLVM fixtures and benchmarks.

**The value-semantics corpus once `MEM004` is enforced (M2, 2026-11-25).**
The cases of `packages/analyzer/tests/cases/value-semantics/` store structures whose source is read later, without `copy`, and print the value semantics of the implicit copy the trunk makes. When M8 reports `MEM004` (a hint, then an error with M12), give the table generator (`packages/analyzer/tests/value_semantics_table.rs`) both forms: the store without `copy` expects `MEM004`, the store with `copy` keeps the `-- prints:`; migrate the repros and the ported `ownership-*.fa` cases the same way (M9 to M11).
