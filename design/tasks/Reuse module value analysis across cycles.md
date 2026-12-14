---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - types
  - tests
  - performance
---

# Reuse module value analysis across cycles

**`module_values_used` walks a cycle again for each of its members (module-values-final, 2026-12-09).**
The mark of a function still analyzed is kept for the function asked about only, and each member's final set is built by its own walk: quadratic in the length of a cycle (the reviewer's `design/reviews/repros/module-values-final/review-3/generate-ring.py`: `ring 1000` 0.70 s against 0.46 on `integrate/o`, `ring 1500` 1.40 against 0.88; the shapes of `generate-large.py` are at or under the base). The reviewer's fix for the walk during the analysis: test the mark of every function the worklist pops, before its `Done` test.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
