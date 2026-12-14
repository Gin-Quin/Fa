---
status: backlog
priority: Non classée
milestone: beta
area: Calls
tags:
  - javascript
  - collections
  - calls
  - unions
---

# Print tuples in JavaScript unions and CArrays

Preserve tuple formatting when a container or a union supplies the tuple's type. Use parentheses around tuple items and square brackets around array elements.

**JavaScript prints a tuple inside a `CArray` as an array.** `[["y", [2]]]` on Bun, `[("y", [2])]` natively; inside an `Array` both print `[("x", [1])]`. Program: `design/reviews/repros/native-leftovers/review-2/tuple-printing.fa`.

**On Bun, a tuple printed through a union prints as an array.** `let held: (Integer, String) | String = (1, "a")`: Bun `[1, "a"]`, native `(1, "a")`, as the tuple alone prints on both (`design/reviews/repros/architect-union-boxing/n2.fa`, `h-scalars.fa`).
