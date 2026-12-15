---
status: todo
priority: P5
milestone: alpha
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

[Save an explicit copy, then call a borrowed lambda](../reviews/repros/alpha-projections/snapshot-argument.fa). On `8cf0cddbc` the two saved values must stay at 3, while the parameter after the callback and the caller's record must both read 5. Native O0 and O3 print `3 3 3` then 3. JavaScript gives `3 3 5` then 5. A callback with its own declared mutation works natively. Preserve the write with either contract. Check [implicit value storage](Align%20copy%20semantics%20for%20mutating%20parameter%20aliases.md) separately.
