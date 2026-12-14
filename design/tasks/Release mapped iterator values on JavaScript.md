---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - collections
  - calls
  - ownership
---

# Release mapped iterator values on JavaScript

**JavaScript leaves the values a `map` made in an iterator given as an argument.**
`made_by_map` (`analyzer/src/lower/copies.rs`) reads a chain back from the syntax and through locals, like the native `iterator_plan`; a function's `Iterator<Resource>` parameter is not followed, so a `for` loop over it there destroys nothing (a leak, never a second destroy). Natively such an iterator is refused as unsupported.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)
