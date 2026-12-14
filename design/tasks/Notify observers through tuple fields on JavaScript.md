---
status: todo
priority: P4
area: Reactivity
tags:
  - javascript
  - collections
  - types
  - reactivity
---

# Notify observers through tuple fields on JavaScript

**On JavaScript, a write of a `state` field through a tuple element runs no observer.**
`mutable pair = (Counter { label = "p", count = 5 }, 4)`, a `watch` printing `pair[0].count`, then `pair[0].count = 9` and `await Task.yield()`: Bun prints `pair 5`, `end`; native prints `pair 5`, `pair 9`, `end` (the expected output). Program: `design/reviews/repros/state-field-source-in-object/tuple-field.fa`.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
