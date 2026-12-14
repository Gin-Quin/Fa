---
status: todo
priority: P1
milestone: alpha
area: Runtime
tags:
  - collections
  - types
  - unions
  - runtime
---

# Distinguish Pool and Columnar in type tests

**A union of a pool and a columnar: `is` doesn't tell them apart.**
Both are distinct runtime kinds. In [`design/reviews/repros/comptime-is-kinds/pool-and-columnar.fa`](../reviews/repros/comptime-is-kinds/pool-and-columnar.fa), `Pool<Point> | Columnar<Point>` is accepted but both alternatives use `FaPool`. Bun prints `true true` for either object collection. [The static row](Distinguish%20Pool%20and%20Columnar%20at%20compile%20time.md) has its own evaluator problem.

**On Bun, a `Pool` stored in `Pool<Point> | Columnar<Point>` answers true to `is Columnar<Point>`.** Native says false (`design/reviews/repros/architect-union-boxing/n3.fa`).

[Different element types](../reviews/repros/alpha-drops/columnar.fa) also need exclusive tests. Bun at `1a904fba1` prints `true true` twice, whereas native prints `false true` then `true false`. Preserve the collection kind on creation, copying, filtering and transfer, while keeping ordered columnars in the array kind. Both concrete runtime kinds must remain supported.
