---
status: todo
priority: P4
area: Reactivity
tags:
  - references
  - reactivity
---

# Track reactive sources for other element references

**The other references to an element keep no source (after the loop element sources).** A map's `(key, value)`, a destructured pattern (the element's child, then the field), pools and columnars, `array.values()`, a local `function` of the body writing through the variable (a lambda of the body has the place: it is walked where it is written): each with the key `collection[key]` takes.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
