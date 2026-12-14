---
status: backlog
priority: Non classée
area: Runtime
tags:
  - types
  - runtime
---

# Adapt numeric comparison literals to optional types

**A number literal compared with an optional doesn't adapt.** With `optional: Float?`, `optional == 3` is `E-CMP-1` ("cannot compare a `Float?` with an `Integer`"), while `plain == 3` with a `Float` is accepted: the comparison doesn't give the literal the optional as its expected type. Program: `design/reviews/repros/number-literal-union/compare.fa`.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)
