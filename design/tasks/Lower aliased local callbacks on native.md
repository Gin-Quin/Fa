---
status: backlog
priority: Non classée
area: Closures
tags:
  - native
  - calls
  - codegen
  - closures
---

# Lower aliased local callbacks on native

**Natively, a local alias of a local function given as a callback is refused.**
`function score = (item: Integer): Integer => item * factor; function other = score; [2, 4].map(other)` stops with "this function value is not supported by the native backend yet" at `other` (`function_value`, `lower/closures.rs`); Bun prints `18`; `map(score)` runs. Programs: `design/reviews/repros/wasm-generic-indirect/review-1/alias-plain.fa`, `design/reviews/repros/wasm-generic-indirect/review-1/alias-generic.fa`.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
