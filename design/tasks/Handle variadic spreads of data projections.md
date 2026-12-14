---
status: backlog
priority: Non classée
area: Ownership
tags:
  - calls
  - ownership
---

# Handle variadic spreads of data projections

**A spread into a variadic parameter of a data projection (follow-up of E3k).** `consume(...rows)` where `consume = (...items: { value: Integer })` and `rows` holds resources is refused: the spread judges the source's items, not the projection the parameter keeps (`review-round-2/variadic-projection/`). Decide whether a spread converts each item to the element type as `copy` does.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)
