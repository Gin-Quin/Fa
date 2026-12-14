---
status: backlog
priority: Non classée
area: Closures
tags:
  - tests
  - calls
  - codegen
  - closures
---

# Generate a callback flow test matrix

**A generated matrix of callback flows (follow-up of task 44, decided by Fable, 2026-12-02).**
In the style of `generated_reference_matrix`: flow form (the patterns, defaults, operators, built-ins and `when` forms of `callback-escapes-through-values.fa`) × use (returned, kept by a callee, called only) × how the caller passes the lambda (positional, named, a `do` block), each on Bun and the six LLVM configurations with the leak check; seeded by the review's scripts (`design/reviews/repros/native-top-level-loop-item-2/review-10/`).

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
