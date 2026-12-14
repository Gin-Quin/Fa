---
status: backlog
priority: Non classée
milestone: next
area: Benchmarks
tags:
  - collections
  - performance
  - benchmarks
depends-on:
  - "[[Relink owned pools on copy and move]]"
  - "[[Implement direct object links on JavaScript]]"
---

# Port recursive benchmarks to growing pool links

Port `binary-trees`, `calc`, `graph`, `interp`, `scene`, `sexp` and `tree` following the [port audit](../../benchmarks/audit/ports/README.md) and [implementation plan](../pool-links.md#implementation-and-evidence), slice 8. Update each Rust pairing and keep each recursive variant.

- For `scene`, convert the scene-children probe to explicit links.
- For `sexp`, preserve reverse sibling order and the parser error path.
