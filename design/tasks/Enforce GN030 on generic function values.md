---
status: backlog
priority: Non classée
area: Generics
tags:
  - checks
  - generics
ids:
- WP10
---

# Enforce GN030 on generic function values

**GN030 and review m1.**
Complete lambda/function-type parameter restrictions, legal named/literal-lambda/forwarded arguments, static cases and generic return annotations. Also reject an inferred generic return (`function wrap = () => identity`) at its declaration; callers currently get misleading GN015 errors. Test local/imported forwarding and allowed specialization. Also reject stored generic lambdas hidden under parentheses or `copy`: the pre-existing group wrapper bypasses E-DECL-6, and inferred stored forall values must still follow GN030.

[Generic follow-ups](../todo.md#Generic%20follow-ups)
