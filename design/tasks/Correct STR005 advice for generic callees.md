---
status: backlog
priority: Non classée
area: Effects
tags:
  - calls
  - generics
  - checks
  - effects
---

# Correct STR005 advice for generic callees

**`STR005` advises "make it generic" for a generic callee given a wider type argument (same review).** `add<Point?>(points, none)` on an `Array<Point>`: the refusal is right, the advice should name the call's type argument. Program: `design/reviews/repros/effects-callee-mapping/review-1/c07-widened-forms.fa` line 25.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
