---
status: backlog
priority: Non classée
area: Unions
tags:
  - javascript
  - types
  - generics
  - unions
---

# Print generic enumeration members on JavaScript

**On JavaScript, an enumeration member printed through a type parameter prints its index.**
`function show = <Item>(item: Item) => console.log(item)` given `Color.blue`, a `Color | Boolean` holding it, or an array of that union: Bun and Node print `2`, `2`, `[2]`, native `blue`, `blue`, `[blue]` (`design/reviews/repros/js-union-enum-print/generic-enumeration.fa`). The instance prints from its representation (`faFormatNested`), which doesn't know the enumeration: the printing of a type parameter needs the type the instance is given.

[Unions and patterns](../todo.md#Unions%20and%20patterns)
