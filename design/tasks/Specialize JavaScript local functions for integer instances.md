---
status: backlog
priority: Non classée
area: References
tags:
  - javascript
  - types
  - closures
  - references
---

# Specialize JavaScript local functions for integer instances

**JavaScript: a local function declared in an integer instance computes as `Float`.**
`function quadruple = <Value: Integer | Float>(value: Value): Value => { function four = (): Value => value * 4; four() }`, `quadruple(4_503_599_627_370_496)` prints `18014398509481984` on Bun, where an integer instance stops with the overflow `(±(2^53 − 1) on JavaScript)` (`design/reviews/repros/js-escaping-copies/review-1/variant-inside.fa`): `function_declaration` sets `numeric_bindings` to the declared function's own variant (`functions.rs`, `self.numeric_bindings = numeric…`), dropping the enclosing instance's. Start from the enclosing bindings and extend them with the variant's (js-escaping-copies restored them after the declaration, not inside it).

[References held across operations](../todo.md#References%20held%20across%20operations)
