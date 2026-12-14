---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - types
  - calls
  - checks
  - diagnostics
---

# Describe anonymous type methods correctly

**A message shows a required method of an anonymous type as a function field.**
The `Object` arm of `types/display.rs` writes a `METHOD` field without its `self`: `{ name: (self) => String }` shows as `{ name: () => String }`, so the example of `GN019` for an inline type, `<Item: { name: () => String }>`, is refused when followed (`STR001`), and `GN013` reads "`Item` requires a `(Comparable) => Integer`". Write `self` first in a `METHOD` field's function type. Program: `design/reviews/repros/structural-methods/review-1/inline-only.fa`.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
