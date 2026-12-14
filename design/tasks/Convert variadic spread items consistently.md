---
status: backlog
priority: Non classée
milestone: alpha
area: Calls
tags:
  - native
  - calls
  - ownership
---

# Convert variadic spread items consistently

**Spreads into variadic parameters.**
An array of wider objects: Bun stops in `copy$Lists`, native refuses the conversion (`design/reviews/repros/variadic-items-only/review-1/spread-wide.fa`). A generic callee with a variadic `Array<Item>` parameter is refused natively (`design/reviews/repros/variadic-items-only/review-1/generic-callee.fa`). A started call that changes spread items needs an existing `Array` with the same item layout. Extending this to other storage, including `GrowingArray`, requires writing back to the original elements.

**A spread into a variadic parameter of a data projection (follow-up of E3k).** `consume(...rows)` where `consume = (...items: { value: Integer })` and `rows` holds resources is refused: the spread judges the source's items, not the projection the parameter keeps (`review-round-2/variadic-projection/`). Decide whether a spread converts each item to the element type as `copy` does.
