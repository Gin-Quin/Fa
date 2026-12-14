---
status: todo
priority: P5
area: Calls
tags:
  - native
  - ownership
  - closures
  - calls
---

# Preserve mutations of flat records in native borrowed lambdas

**A borrowed lambda's change of its parameter is lost natively for a flat object (pre-existing; found by the reviewer of `references-flush-and-generic`, 2026-12-09).**
`function applyPlain = (cell: Cell<Point>, action: (value: Cell<Point>) => Void) => action(cell)`, then `applyPlain(direct, (value) => { value.value = Point { x = 9, y = 9 } })` and `direct.value.x`: Bun prints `9`, native `1` (generic or not; -O0 and -O3, no leak). Programs: `design/reviews/repros/references-flush-and-generic/review-1/q16-lambda-change-native.fa`, the last line of `design/reviews/repros/references-flush-and-generic/review-1/q15-valid-run.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
