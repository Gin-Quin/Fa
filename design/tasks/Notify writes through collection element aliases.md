---
status: todo
priority: P4
area: Reactivity
tags:
  - collections
  - references
  - reactivity
---

# Notify writes through collection element aliases

**A write through a `use` of an element of a reactive collection notifies nothing (the `use` half of the loop element sources; after them).** Entry = the place of the `use`'s value, the hidden source at the declaration, on both engines (`design/reviews/repros/architect-loop-element-source/use-element.fa`: `first 5`, `length` once).

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
