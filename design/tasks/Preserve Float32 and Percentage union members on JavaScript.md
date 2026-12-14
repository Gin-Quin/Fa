---
status: backlog
priority: Non classée
area: Unions
tags:
  - javascript
  - types
  - native
  - unions
---

# Preserve Float32 and Percentage union members on JavaScript

**On JavaScript, a `Float32` or `Percentage` member of a union prints as a `Float`.**
`let u: Float32 | String = half` (`half: Float32 = 0.1`) prints `0.10000000149011612` on Bun, Node and web, `0.1` natively; `let p: Percentage | String = 50%` prints `0.5` (natively `50%`); the same for an `if` or a `when` whose sides make such a union (`design/reviews/repros/conditional-typed-by-its-sides/js-float32-union-member.fa`). A union value carries no member on JavaScript: printing it reads the JavaScript number. For the union work of `codegen-js`.

[Unions and patterns](../todo.md#Unions%20and%20patterns)
