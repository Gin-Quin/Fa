---
status: backlog
priority: Non classée
area: Unions
tags:
  - native
  - codegen
  - interpreter
  - unions
---

# Lower compile-time conditional values on native

**Natively, a compile-time `@if` used as a value is refused.** `let a = @if debug { 1 } @else { "one" }` and `console.log(@if debug { 7 } @else { 8 })`: "a value of type `Void` is not supported by the native backend yet"; Bun prints `1` and `7` (`design/reviews/repros/conditional-typed-by-its-sides/comptime-if-value.fa`).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
