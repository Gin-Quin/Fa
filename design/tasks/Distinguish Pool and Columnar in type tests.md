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
Both are distinct runtime kinds, so `Pool<Point> | Columnar<Point>` is accepted, but on Bun both are an `FaPool` (`true true` for either test of the pool), and at compile time both are a `Value::Pool` (`true true` for every value, also for `Pool<Integer> | Columnar<Point>`, which Bun tells apart). Either the values carry their kind (an `FaColumnar` class; a flag of the interpreter's `Pool`) or the union rule refuses the pair. Program: `design/reviews/repros/comptime-is-kinds/pool-and-columnar.fa`.

**On Bun, a `Pool` stored in `Pool<Point> | Columnar<Point>` answers true to `is Columnar<Point>`.** Native says false (`design/reviews/repros/architect-union-boxing/n3.fa`).

[Different element types](../reviews/repros/alpha-drops/columnar.fa) also need exclusive tests. Bun at `1a904fba1` prints `true true` twice, whereas native prints `false true` then `true false`. Preserve the collection kind on creation, copying, filtering and transfer, while keeping ordered columnars in the array kind. Both concrete runtime kinds must remain supported.
