---
status: backlog
priority: Non classée
area: References
tags:
  - native
  - collections
  - types
  - references
---

# Load indexed optional elements on native

**Natively, an optional element read by index is not loaded.**
`pair(values[0], churn(values))` with `values: Array<Integer?> = [7, none]` and `churn` deleting the element and reallocating prints `none 1` natively with the leak check at -O0 and -O3, `7 1` on Bun; `values.get(0)` prints `7` everywhere. The analyzer now holds every optional operand (accepted on the trunk); when the native index read of an optional loads its value, a leak-check run lets a union with `none` back into `is_loaded`, and `inline-array-variants.fa` can read its `get`s inline again.

[References held across operations](../todo.md#References%20held%20across%20operations)
